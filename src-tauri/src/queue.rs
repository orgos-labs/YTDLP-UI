//! The download list: runs a few at a time, reports progress, and survives a restart.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::args::{self, JobOptions};
use crate::errors::{self, Fix, Problem};
use crate::maglev::{Kind, Maglev, Step};
use crate::process::{self, Spawned, Tree};
use crate::progress::{self, Event, Progress};
use crate::tools::Tools;

const LOG_LINES: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    Stopped,
    Done,
    /// A playlist where some items failed.
    Partial,
    Failed,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewJob {
    #[serde(default)]
    pub kind: Kind,
    /// Which files of a torrent to get. Nothing means all of them.
    #[serde(default)]
    pub files: Option<Vec<u32>>,
    pub url: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub site: String,
    #[serde(default)]
    pub options: JobOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub files: Option<Vec<u32>>,
    /// What Maglev calls this download.
    #[serde(default)]
    pub maglev_id: Option<String>,
    pub url: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub site: String,
    pub options: JobOptions,
    pub status: Status,
    /// What is happening right now, or a short remark once finished.
    pub activity: String,
    pub progress: Progress,
    /// Position in a playlist.
    pub item: Option<(u32, u32)>,
    pub item_title: Option<String>,
    pub file: Option<String>,
    pub file_count: u32,
    pub problem: Option<Problem>,
    #[serde(skip)]
    log: VecDeque<String>,
    /// Goes up on every start, so a run that was stopped can't touch the one after it.
    #[serde(skip)]
    run: u64,
}

pub enum Update<'a> {
    One(&'a Job),
    All(&'a [Job]),
}

type Listener = Box<dyn Fn(Update) + Send + Sync>;

struct State {
    jobs: Vec<Job>,
    running: HashMap<String, Arc<Tree>>,
    max_parallel: usize,
}

pub struct Queue {
    state: Mutex<State>,
    tools: Arc<Tools>,
    maglev: Arc<Maglev>,
    /// Held while telling Maglev to start or pause, so a quick Stop then Resume can't end up paused.
    maglev_turn: tokio::sync::Mutex<()>,
    file: PathBuf,
    archive: PathBuf,
    listener: Listener,
}

impl Queue {
    pub fn new(data_dir: &Path, tools: Arc<Tools>, maglev: Arc<Maglev>, max_parallel: usize, listener: Listener) -> Arc<Self> {
        let file = data_dir.join("queue.json");
        let mut jobs: Vec<Job> = read_json(&file);
        for job in jobs.iter_mut().filter(|j| matches!(j.status, Status::Running | Status::Queued)) {
            job.status = Status::Stopped;
            job.activity = "Stopped when the app closed".into();
        }
        Arc::new(Queue {
            state: Mutex::new(State { jobs, running: HashMap::new(), max_parallel: max_parallel.max(1) }),
            tools,
            maglev,
            maglev_turn: tokio::sync::Mutex::new(()),
            file,
            archive: data_dir.join("downloaded.txt"),
            listener,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn archive(&self) -> String {
        self.archive.to_string_lossy().into_owned()
    }

    pub fn jobs(&self) -> Vec<Job> {
        self.lock().jobs.clone()
    }

    pub fn log(&self, id: &str) -> Vec<String> {
        self.lock().jobs.iter().find(|j| j.id == id).map_or(vec![], |j| j.log.iter().cloned().collect())
    }

    pub fn is_busy(&self) -> bool {
        !self.lock().running.is_empty()
    }

    /// Checks every job first, so a mistake in one doesn't leave half of them added.
    pub fn add(self: &Arc<Self>, new: Vec<NewJob>) -> Result<(), String> {
        for job in &new {
            if job.url.trim().is_empty() {
                return Err("There's no link to download.".into());
            }
            args::build(&job.options, &self.archive())?;
        }
        let mut state = self.lock();
        state.jobs.extend(new.into_iter().map(|n| Job {
            id: uuid::Uuid::new_v4().to_string(),
            kind: n.kind,
            files: n.files,
            maglev_id: None,
            url: n.url,
            title: n.title,
            thumbnail: n.thumbnail,
            site: n.site,
            options: n.options,
            status: Status::Queued,
            activity: "Waiting".into(),
            progress: Progress::default(),
            item: None,
            item_title: None,
            file: None,
            file_count: 0,
            problem: None,
            log: VecDeque::new(),
            run: 0,
        }));
        self.pump(&mut state);
        Ok(())
    }

    /// Ends the download but keeps what is already on disk, so it can carry on later.
    pub fn stop(self: &Arc<Self>, ids: &[String]) {
        let mut state = self.lock();
        for id in ids {
            if let Some(tree) = state.running.remove(id) {
                tree.kill();
            }
            if let Some(job) = state.jobs.iter_mut().find(|j| j.id == *id) {
                if matches!(job.status, Status::Running | Status::Queued) {
                    job.status = Status::Stopped;
                    job.activity = "Stopped".into();
                    job.progress.speed = None;
                    job.progress.eta = None;
                }
            }
        }
        self.pump(&mut state);
    }

    /// `login` replaces the saved sign-in, which is how "choose a browser and retry" works.
    pub fn resume(self: &Arc<Self>, ids: &[String], login: Option<&JobOptions>) {
        let mut state = self.lock();
        for job in state.jobs.iter_mut().filter(|j| ids.contains(&j.id)) {
            if matches!(job.status, Status::Running | Status::Queued) {
                continue;
            }
            if let Some(new) = login {
                job.options.browser = new.browser.clone();
                job.options.cookies_file = new.cookies_file.clone();
                job.options.username = new.username.clone();
                job.options.password = new.password.clone();
            }
            job.status = Status::Queued;
            job.activity = "Waiting".into();
            job.problem = None;
        }
        self.pump(&mut state);
    }

    pub fn remove(self: &Arc<Self>, ids: &[String]) {
        let mut state = self.lock();
        for id in ids {
            if let Some(tree) = state.running.remove(id) {
                tree.kill();
            }
        }
        for job in state.jobs.iter().filter(|j| ids.contains(&j.id) && j.status != Status::Running) {
            if let Some(id) = job.maglev_id.clone() {
                let (maglev, folder) = (self.maglev.clone(), job.options.folder.clone());
                tauri::async_runtime::spawn_blocking(move || maglev.discard(&id, &folder));
            }
        }
        state.jobs.retain(|j| !ids.contains(&j.id));
        self.pump(&mut state);
    }

    pub fn set_max_parallel(self: &Arc<Self>, max: usize) {
        let mut state = self.lock();
        state.max_parallel = max.max(1);
        self.pump(&mut state);
    }

    /// Starts waiting jobs while there's room, then saves and announces the new list.
    fn pump(self: &Arc<Self>, state: &mut State) {
        let mut free = state.max_parallel.saturating_sub(
            state.jobs.iter().filter(|j| j.status == Status::Running).count(),
        );
        for job in state.jobs.iter_mut().filter(|j| j.status == Status::Queued) {
            if free == 0 {
                break;
            }
            free -= 1;
            job.status = Status::Running;
            job.activity = "Starting".into();
            job.progress = Progress::default();
            job.item = None;
            job.item_title = None;
            job.file_count = 0;
            job.log.clear();
            job.run += 1;
            let (queue, id, run) = (self.clone(), job.id.clone(), job.run);
            tauri::async_runtime::spawn(async move { queue.run(id, run).await });
        }
        self.save(&state.jobs);
        (self.listener)(Update::All(&state.jobs));
    }

    fn save(&self, jobs: &[Job]) {
        if let Err(e) = write_json(&self.file, &jobs) {
            eprintln!("couldn't save the queue: {e}");
        }
    }

    /// Runs `change` on the job if this run is still the current one.
    fn with_job<T>(&self, id: &str, run: u64, change: impl FnOnce(&mut Job) -> T) -> Option<T> {
        let mut state = self.lock();
        let job = state.jobs.iter_mut().find(|j| j.id == id && j.run == run && j.status == Status::Running)?;
        Some(change(job))
    }

    async fn run(self: Arc<Self>, id: String, run: u64) {
        let kind = self.with_job(&id, run, |j| j.kind).unwrap_or_default();
        let outcome = if kind == Kind::Video {
            self.download(&id, run).await
        } else {
            self.download_with_maglev(&id, run, kind).await
        };
        let mut state = self.lock();
        let Some(job) = state.jobs.iter_mut().find(|j| j.id == id && j.run == run && j.status == Status::Running) else {
            return; // Stopped or removed in the meantime.
        };
        job.progress.speed = None;
        job.progress.eta = None;
        match outcome {
            Ok(remark) => {
                job.status = Status::Done;
                job.activity = remark;
                job.progress.percent = Some(100.0);
            }
            Err(problem) => {
                let some_worked = job.options.is_playlist && job.file_count > 0;
                job.status = if some_worked { Status::Partial } else { Status::Failed };
                job.activity = if some_worked { "Some items couldn't be downloaded".into() } else { problem.title.clone() };
                job.problem = Some(problem);
            }
        }
        state.running.remove(&id);
        self.pump(&mut state);
    }

    /// Runs `work` on a thread that may block.
    async fn blocking<T: Send + 'static>(&self, work: impl FnOnce(&Maglev) -> T + Send + 'static) -> Result<T, Problem> {
        let maglev = self.maglev.clone();
        tokio::task::spawn_blocking(move || work(&maglev)).await
            .map_err(|e| Problem::new("The download didn't work", "", Fix::Retry, &e.to_string()))
    }

    async fn download_with_maglev(&self, id: &str, run: u64, kind: Kind) -> Result<String, Problem> {
        let stopped = || Problem::new("Stopped", "", Fix::Retry, "");
        let turn = self.maglev_turn.lock().await;
        let job = self.with_job(id, run, |j| j.clone()).ok_or_else(stopped)?;
        let folder = job.options.folder.clone();
        let mid = self.blocking(move |m| m.start(kind, &job.url, job.files.as_deref(), job.maglev_id.as_deref(), &job.options)).await??;
        {
            let mut state = self.lock();
            if let Some(job) = state.jobs.iter_mut().find(|j| j.id == id) {
                job.maglev_id = Some(mid.clone());
            }
            self.save(&state.jobs);
        }
        drop(turn);

        loop {
            let step = { let mid = mid.clone(); self.blocking(move |m| m.step(&mid)).await? };
            let current = self.with_job(id, run, |job| {
                if let Step::Working { activity, progress, title } = &step {
                    job.activity = activity.clone();
                    job.progress = progress.clone();
                    if let (Some(title), true) = (title, job.title.is_empty() || job.title == job.url) {
                        job.title = title.clone();
                    }
                }
                if let Step::Done { file, .. } = &step {
                    job.file = file.clone();
                    job.file_count = 1;
                }
                (self.listener)(Update::One(job));
            });
            if current.is_none() {
                let _turn = self.maglev_turn.lock().await;
                let now = self.lock().jobs.iter().find(|j| j.id == id).map(|j| j.status);
                match now {
                    None => self.blocking(move |m| m.discard(&mid, &folder)).await?,
                    Some(Status::Running) => {} // Already started again.
                    Some(_) => self.blocking(move |m| m.pause(&mid)).await?,
                }
                return Err(stopped());
            }
            match step {
                Step::Working { .. } => tokio::time::sleep(Duration::from_millis(400)).await,
                Step::Failed(problem) => {
                    self.blocking(move |m| m.pause(&mid)).await?;
                    return Err(problem);
                }
                Step::Done { remark, .. } => {
                    self.blocking(move |m| m.finished(kind, &mid)).await?;
                    return Ok(remark.into());
                }
            }
        }
    }

    async fn download(&self, id: &str, run: u64) -> Result<String, Problem> {
        let (url, options) = self
            .with_job(id, run, |j| (j.url.clone(), j.options.clone()))
            .ok_or_else(|| Problem::new("Stopped", "", Fix::Retry, ""))?;
        let exe = self.tools.ytdlp().map_err(|m| Problem::new("yt-dlp isn't installed", &m, Fix::Tools, ""))?;
        // Passwords aren't saved, so a job from an earlier session has to ask for them again.
        let needs_password = !options.username.is_empty() && options.password.is_empty();
        let fix = if needs_password { Fix::Login } else { Fix::None };
        let built = args::build(&options, &self.archive()).map_err(|m| Problem::new(&m, "", fix, ""))?;

        let mut all = progress::plumbing_args();
        all.extend(self.tools.location_args());
        all.extend(built.args.iter().cloned());
        let stdin = built.stdin();
        if stdin.is_some() {
            all.extend(["--config-locations".into(), "-".into()]);
        }
        all.extend(["--".into(), url]);

        let Spawned { mut child, tree } = process::spawn(&exe, &all, stdin.as_deref())
            .map_err(|e| Problem::new("Couldn't start yt-dlp", "Reinstall it from Settings, under Updates.", Fix::Tools, &e.to_string()))?;
        {
            // Registering under the lock closes the gap where Stop was pressed during start-up.
            let mut state = self.lock();
            if !state.jobs.iter().any(|j| j.id == id && j.run == run && j.status == Status::Running) {
                tree.kill();
                return Err(Problem::new("Stopped", "", Fix::Retry, ""));
            }
            state.running.insert(id.into(), tree);
        }

        let (stdout, stderr) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let mut already_have = 0;
        let mut errors = String::new();
        let status = {
            let out = process::read_lines(stdout, |line| already_have += u32::from(self.on_output(id, run, line)));
            let err = process::read_lines(stderr, |line| {
                if line.starts_with("ERROR:") && errors.len() < 64 * 1024 {
                    errors.push_str(line);
                    errors.push('\n');
                }
                self.on_output(id, run, line);
            });
            let reading = async { tokio::join!(out, err) };
            tokio::pin!(reading);
            // A program started by --exec can hold the output open, so don't wait for it forever.
            tokio::select! {
                _ = &mut reading => child.wait().await,
                status = child.wait() => {
                    let _ = tokio::time::timeout(Duration::from_secs(3), &mut reading).await;
                    status
                }
            }
        };
        let code = status.ok().and_then(|s| s.code()).unwrap_or(-1);
        let files = self.with_job(id, run, |j| j.file_count).unwrap_or(0);

        // 101 means a limit such as --max-downloads was reached, which is what was asked for.
        if code != 0 && code != 101 {
            let text = if errors.is_empty() { self.log(id).join("\n") } else { errors };
            return Err(errors::explain(&text));
        }
        Ok(match (files, already_have) {
            (0, 1) => "You already have this".into(),
            (0, n) if n > 1 => "You already have all of these".into(),
            (0, _) => "Finished. No media file was saved".into(),
            (1, _) => "Finished".into(),
            (n, _) => format!("Finished, {n} files"),
        })
    }

    /// Returns true when the line says the item was downloaded before.
    fn on_output(&self, id: &str, run: u64, line: &str) -> bool {
        let event = progress::parse(line);
        let seen = event == Event::AlreadyHave;
        let mut state = self.lock();
        let Some(job) = state.jobs.iter_mut().find(|j| j.id == id && j.run == run && j.status == Status::Running) else {
            return seen;
        };
        let mut log = None;
        match event {
            Event::Noise => return seen,
            Event::Download { progress, title, activity } => {
                job.progress = progress;
                job.activity = activity.into();
                if let Some(title) = title {
                    if job.options.is_playlist {
                        job.item_title = Some(title);
                    } else if job.title.is_empty() || job.title == job.url {
                        job.title = title;
                    }
                }
            }
            Event::Clip { seconds, bytes } => {
                job.activity = "Downloading".into();
                job.progress = Progress {
                    percent: args::clip_length(&job.options).map(|length| (seconds / length * 100.0).clamp(0.0, 100.0)),
                    downloaded: bytes,
                    ..Default::default()
                };
            }
            Event::Step(name) => {
                job.activity = name.into();
                job.progress = Progress::default();
            }
            Event::Item { index, count } => {
                job.item = Some((index, count));
                log = Some(line.to_string());
            }
            Event::File { path, title } => {
                log = Some(format!("Saved {path}"));
                job.file = Some(path);
                job.file_count += 1;
                if let (Some(title), true) = (title, job.title.is_empty() || job.title == job.url) {
                    if !job.options.is_playlist {
                        job.title = title;
                    }
                }
            }
            Event::AlreadyHave | Event::Text => log = Some(line.to_string()),
        }
        if let Some(text) = log {
            if job.log.len() == LOG_LINES {
                job.log.pop_front();
            }
            job.log.push_back(text);
        }
        (self.listener)(Update::One(job));
        seen
    }
}

/// Reads a saved file. One that can't be understood is kept beside the new one instead of being overwritten.
pub fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = std::fs::read(path) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        eprintln!("couldn't read {}: {e}", path.display());
        let _ = std::fs::rename(path, path.with_extension("unreadable.json"));
        T::default()
    })
}

/// Writes to a second file first, so a crash can't leave a half-written one.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, serde_json::to_vec(value)?)?;
    std::fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::read_json;

    #[test]
    fn keeps_a_damaged_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("queue.json");
        assert!(read_json::<Vec<u8>>(&file).is_empty());
        std::fs::write(&file, "[1,2").unwrap();
        assert!(read_json::<Vec<u8>>(&file).is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("queue.unreadable.json")).unwrap(), "[1,2");
    }
}
