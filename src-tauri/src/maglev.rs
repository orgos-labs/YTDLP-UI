//! Torrents and plain file downloads, done by Maglev's engine (GPL-3.0, github.com/Kaos599/Maglev).
//!
//! The engine starts the first time it's needed. It stays off the torrent network until a torrent is added, so
//! people who only save videos never open a port. Every function here blocks; call them from a blocking thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use maglev_core::engine::{set_network_off, STARTUP_HOLD};
use maglev_core::source::{parse_source, Source};
use maglev_core::{EngineError, ErrorCode, MaglevEngine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::args::JobOptions;
use crate::errors::{Fix, Problem};
use crate::probe::{Entry, Preview};
use crate::progress::Progress;

/// Which engine handles a job.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Video,
    Torrent,
    File,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sharing {
    /// Keep uploading a finished torrent to others until the app closes.
    pub after_done: bool,
    /// Like "500K". Empty for no limit.
    pub upload_limit: String,
}

struct Running {
    engine: Arc<MaglevEngine>,
    torrents: bool,
    proxy: Option<String>,
    sharing: Sharing,
}

pub struct Maglev {
    dir: PathBuf,
    running: Mutex<Option<Running>>,
    sharing: Mutex<Sharing>,
}

/// How one download is doing.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Working { activity: String, progress: Progress, title: Option<String> },
    Done { file: Option<String>, remark: &'static str },
    Failed(Problem),
}

/// Files people download as they are. Media is left out: yt-dlp reads those links and can convert them.
const FILE_TYPES: &[&str] = &[
    "zip", "7z", "rar", "tar", "gz", "tgz", "xz", "bz2", "zst", "iso", "img", "exe", "msi", "msix", "apk", "dmg", "pkg",
    "deb", "rpm", "appimage", "jar", "pdf", "epub", "mobi", "cbz", "cbr", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
    "csv", "txt", "ttf", "otf", "psd", "blend", "stl", "bin",
];

fn extension(link: &str) -> Option<String> {
    let path = link.split(['?', '#']).next()?;
    let name = path.split_once("://").map_or(path, |(_, rest)| rest.split_once('/').map_or("", |(_, p)| p));
    name.rsplit(['/', '\\']).next()?.rsplit_once('.').map(|(_, e)| e.to_lowercase())
}

pub fn is_torrent(link: &str) -> bool {
    link.trim().to_lowercase().starts_with("magnet:") || extension(link).as_deref() == Some("torrent")
}

pub fn looks_like_file(link: &str) -> bool {
    link.starts_with("http") && extension(link).is_some_and(|e| FILE_TYPES.contains(&e.as_str()))
}

/// "2M" as bytes a second, the way yt-dlp reads it. 0 means no limit.
fn bytes_per_second(rate: &str) -> u64 {
    let rate = rate.trim().to_uppercase();
    let (number, unit) = match rate.char_indices().last() {
        Some((i, 'K')) => (&rate[..i], 1u64 << 10),
        Some((i, 'M')) => (&rate[..i], 1 << 20),
        Some((i, 'G')) => (&rate[..i], 1 << 30),
        _ => (rate.as_str(), 1),
    };
    number.parse::<f64>().map_or(0, |n| (n * unit as f64) as u64)
}

fn proxy_of(o: &JobOptions) -> Result<Option<String>, Problem> {
    let set = o.advanced.iter().rev().find(|a| a.name == "--proxy").and_then(|a| a.values.first());
    match set.map(|p| p.trim()).filter(|p| !p.is_empty()) {
        None => Ok(None),
        Some(p) if p.to_lowercase().starts_with("socks5") => Ok(Some(p.into())),
        // Going around the proxy without saying so would give away the address someone meant to hide.
        Some(_) => Err(Problem::new(
            "Your proxy doesn't work for this download",
            "Torrents and files need a SOCKS5 proxy. Change it or turn it off in Settings, under Network.", Fix::None, "",
        )),
    }
}

fn explain(e: EngineError) -> Problem {
    use ErrorCode as C;
    let (title, help, fix) = match e.code {
        C::InvalidSource | C::Unsupported => ("This link can't be read", "Copy the whole link and try again.", Fix::None),
        C::MetadataTimeout => ("Nobody is sharing this right now", "Try again later, or find a torrent with more people on it.", Fix::Retry),
        C::Network | C::Stalled => ("Couldn't reach the server", "Check your internet connection and try again.", Fix::Retry),
        C::HttpStatus | C::NotFound | C::ShareGone => ("The file isn't there", "It may have been removed, or the link may be wrong.", Fix::Retry),
        C::DiskFull => ("Your disk is full", "Free up some space or choose another folder.", Fix::Retry),
        C::Permission => ("The file couldn't be saved", "The folder may be protected, or hold a different file with this name. Try another folder.", Fix::Retry),
        C::AuthRequired | C::LinkRefused | C::SharePrivate => ("The site refused this link", "It may need you to sign in. Get a new link from the site and paste it.", Fix::None),
        C::LinkExpired => ("This link has expired", "Get a new link from the site and paste it.", Fix::None),
        C::NotAFile | C::ShareNotAFile | C::ShareFolder => ("This link opens a web page, not a file", "Copy the link of the download button itself.", Fix::None),
        C::ChecksumMismatch | C::FileChanged => ("The file changed on the server", "Remove this download and start it again.", Fix::Retry),
        C::ShareQuota => ("Too many people downloaded this", "The site limits downloads. Try again tomorrow.", Fix::Retry),
        C::FilesMissing => ("Some files were moved or deleted", "Remove this download and add it again.", Fix::None),
        _ => ("The download didn't work", "The details below may say why.", Fix::Retry),
    };
    Problem::new(title, help, fix, &e.message)
}

fn error_in(row: &Value) -> Problem {
    let code = serde_json::from_value(row["error"]["code"].clone()).unwrap_or(ErrorCode::Internal);
    explain(EngineError::new(code, row["error"]["message"].as_str().unwrap_or("")))
}

impl Maglev {
    pub fn new(data_dir: &Path) -> Self {
        Maglev { dir: data_dir.join("maglev"), running: Mutex::default(), sharing: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_sharing(&self, sharing: Sharing) {
        *self.sharing.lock().unwrap_or_else(|e| e.into_inner()) = sharing.clone();
        if let Some(r) = self.lock().as_mut().filter(|r| r.sharing != sharing) {
            if let Err(e) = r.engine.apply_config(&config(&r.proxy, &sharing)) {
                eprintln!("couldn't change the sharing settings: {}", e.message);
            }
            r.sharing = sharing;
        }
    }

    /// The running engine, started or restarted if this download needs something it wasn't started with.
    fn engine(&self, torrents: bool, proxy: Option<String>, folder: &str) -> Result<Arc<MaglevEngine>, Problem> {
        let mut slot = self.lock();
        let mut torrents = torrents;
        let mut carry_on = vec![];
        if let Some(r) = slot.as_ref() {
            if r.proxy == proxy && (r.torrents || !torrents) {
                return Ok(r.engine.clone());
            }
            torrents |= r.torrents;
            carry_on = rows(&r.engine).into_iter().filter(|(_, row)| row["paused_by"].is_null()).map(|(id, _)| id).collect();
            let _ = r.engine.shutdown();
            *slot = None;
        }
        let sharing = self.sharing.lock().unwrap_or_else(|e| e.into_inner()).clone();
        set_network_off(!torrents);
        let engine = MaglevEngine::new(&config(&proxy, &sharing), &self.dir.to_string_lossy(), folder).map_err(explain)?;
        // Android tells the engine about its storage. Here the download folder is an ordinary one.
        engine.set_target_free(-1);
        // What was left from last time waits for the queue to ask for it.
        for (id, row) in rows(&engine) {
            if !carry_on.contains(&id) && row["finished"] != true && row["state"] != "finished" {
                let _ = pause(&engine, &id);
            }
        }
        engine.set_transfers_allowed(true, STARTUP_HOLD).map_err(explain)?;
        *slot = Some(Running { engine: engine.clone(), torrents, proxy, sharing });
        Ok(engine)
    }

    pub fn check(&self, link: &str, kind: Kind, o: &JobOptions, folder: &str) -> Result<Preview, Problem> {
        let proxy = proxy_of(o)?;
        let engine = self.engine(kind == Kind::Torrent, proxy, folder)?;
        if kind == Kind::File {
            let found = engine.probe_url(link, r#"{"allow_lan":true}"#, 20_000).map_err(explain)?;
            return Ok(Preview {
                kind, title: found.name, site: host(link), url: link.into(), size: found.size, ..Default::default()
            });
        }
        let found = engine.resolve_metadata(link, 90_000).map_err(explain)?;
        let entries = found.files.iter().map(|f| Entry {
            index: f.index as usize,
            title: f.path.clone(),
            size: Some(f.length),
            ..Default::default()
        }).collect();
        Ok(Preview {
            kind, title: found.name, site: "Torrent".into(), url: link.into(), size: Some(found.total_bytes),
            entries, ..Default::default()
        })
    }

    pub fn cancel_check(&self, link: &str) {
        let engine = self.lock().as_ref().map(|r| r.engine.clone());
        if let (Some(engine), Ok(Source::Magnet(m))) = (engine, parse_source(link)) {
            let _ = engine.cancel_resolve(&m.info_hash);
        }
    }

    /// Starts a download, or carries on with the one `known` names. Returns the engine's own id for it.
    pub fn start(&self, kind: Kind, link: &str, files: Option<&[u32]>, known: Option<&str>, o: &JobOptions) -> Result<String, Problem> {
        let engine = self.engine(kind == Kind::Torrent, proxy_of(o)?, &o.folder)?;
        if let Some(id) = known {
            match resume(&engine, id) {
                Err(e) if e.code == ErrorCode::NotFound => {}
                other => return other.map(|_| id.to_string()).map_err(explain),
            }
        }
        let limit = Some(bytes_per_second(&o.rate_limit)).filter(|n| *n > 0);
        let add = || -> Result<String, EngineError> {
            if kind == Kind::File {
                let options = json!({ "folder": o.folder, "allow_lan": true, "down_limit_bps": limit });
                return engine.add_download(link, &options.to_string()).map(|a| a.id);
            }
            let options = json!({ "output_folder": o.folder, "only_files": files, "down_limit_bps": limit });
            let added = engine.add_torrent(link, &options.to_string())?;
            if added.needs_choice.is_some() {
                let _ = engine.delete(&added.id, false);
                return Err(EngineError::new(ErrorCode::Permission, "The folder already holds different files with these names."));
            }
            Ok(added.id)
        };
        add().or_else(|e| match (e.code, e.id.clone()) {
            // Left over from a download that is no longer in the list. Files on disk are checked and reused.
            (ErrorCode::Duplicate, Some(old)) => forget(&engine, &old, false).and_then(|()| add()),
            _ => Err(e),
        }).map_err(explain)
    }

    pub fn step(&self, id: &str) -> Step {
        let Some((engine, sharing)) = self.lock().as_ref().map(|r| (r.engine.clone(), r.sharing.after_done)) else {
            return Step::Failed(Problem::new("The download stopped", "Try again to carry on.", Fix::Retry, ""));
        };
        let Some((_, row)) = rows(&engine).into_iter().find(|(i, _)| i == id) else {
            return Step::Failed(Problem::new("The download stopped", "Try again to start over.", Fix::Retry, ""));
        };
        if row.get("held_bytes").is_some() { torrent_step(&row, sharing) } else { file_step(&engine, id, &row) }
    }

    pub fn pause(&self, id: &str) {
        if let Some(r) = self.lock().as_ref() {
            let _ = pause(&r.engine, id);
        }
    }

    /// Forgets a finished download unless it should go on sharing.
    pub fn finished(&self, kind: Kind, id: &str) {
        if let Some(r) = self.lock().as_ref() {
            if kind == Kind::File || !r.sharing.after_done {
                let _ = forget(&r.engine, id, false);
            }
        }
    }

    /// Takes a download out of the engine. Unfinished pieces go too, but never files that were there before.
    pub fn discard(&self, id: &str, folder: &str) {
        let engine = self.lock().as_ref().map(|r| r.engine.clone());
        let Ok(engine) = engine.map_or_else(|| self.engine(false, None, folder), Ok) else { return };
        let Some((_, row)) = rows(&engine).into_iter().find(|(i, _)| i == id) else { return };
        let done = row["finished"] == true || row["state"] == "finished";
        let ours = row.get("held_bytes").is_none() || row["files_were_there"] == false;
        let _ = forget(&engine, id, !done && ours);
    }

    pub fn shutdown(&self) {
        if let Some(r) = self.lock().take() {
            let _ = r.engine.shutdown();
        }
    }
}

fn config(proxy: &Option<String>, sharing: &Sharing) -> String {
    json!({
        // The app's own queue decides how many run at once.
        "max_active_downloads": 0,
        "enable_upnp": false,
        "proxy_url": proxy,
        "stop_when_done": !sharing.after_done,
        "upload_limit_bps": bytes_per_second(&sharing.upload_limit),
    }).to_string()
}

/// Every torrent and file the engine knows, with its id.
fn rows(engine: &MaglevEngine) -> Vec<(String, Value)> {
    let Ok(mut all) = engine.list() else { return vec![] };
    ["torrents", "downloads"].into_iter()
        .flat_map(|key| all[key].as_array_mut().map(std::mem::take).unwrap_or_default())
        .filter_map(|row| Some((row["id"].as_str()?.to_string(), row)))
        .collect()
}

/// Torrents are known by their 40-digit hash, files by an id starting with "dl_".
fn is_file(id: &str) -> bool {
    id.len() != 40
}
fn pause(engine: &MaglevEngine, id: &str) -> Result<(), EngineError> {
    if is_file(id) { engine.pause_download(id) } else { engine.pause(id) }
}
fn resume(engine: &MaglevEngine, id: &str) -> Result<(), EngineError> {
    if !is_file(id) {
        return engine.resume(id).map(|_| ());
    }
    let state = rows(engine).into_iter().find(|(i, _)| i == id).map(|(_, r)| r["state"].clone());
    match state.as_ref().and_then(Value::as_str) {
        Some("error" | "needs_link") => engine.retry_download(id, false).map(|_| ()),
        Some(_) => engine.resume_download(id).map(|_| ()),
        None => Err(EngineError::not_found()),
    }
}
fn forget(engine: &MaglevEngine, id: &str, delete_files: bool) -> Result<(), EngineError> {
    if is_file(id) { engine.remove_download(id, delete_files) } else { engine.delete(id, delete_files) }
}

fn host(link: &str) -> String {
    let rest = link.split_once("://").map_or(link, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest).trim_start_matches("www.").into()
}

fn progress(done: &Value, total: &Value, speed: &Value, eta: &Value) -> Progress {
    let (done, total) = (done.as_f64(), total.as_f64().filter(|t| *t > 0.0));
    Progress {
        percent: done.zip(total).map(|(d, t)| (d / t * 100.0).clamp(0.0, 100.0)),
        downloaded: done,
        total,
        speed: speed.as_f64().filter(|s| *s > 0.0),
        eta: eta.as_f64().filter(|e| *e >= 0.0),
    }
}

fn is_out_of_space(row: &Value) -> bool {
    row["paused_by"] == "storage_full"
}

fn torrent_step(row: &Value, sharing: bool) -> Step {
    let state = row["state"].as_str().unwrap_or("");
    if is_out_of_space(row) {
        return Step::Failed(explain(EngineError::new(ErrorCode::DiskFull, "")));
    }
    if row["finished"] == true {
        let folder = row["output_folder"].as_str().map(PathBuf::from);
        // One file is shown itself; several are shown as their folder.
        let single = folder.as_ref().zip(row["main_file"].as_str()).map(|(f, n)| f.join(n)).filter(|p| p.is_file());
        let named = folder.as_ref().zip(row["name"].as_str()).map(|(f, n)| f.join(n)).filter(|p| p.exists());
        let file = named.or(single).or(folder).map(|p| p.to_string_lossy().into_owned());
        return Step::Done { file, remark: if sharing { "Finished, sharing with others" } else { "Finished" } };
    }
    if state == "ERROR" || !row["error"].is_null() {
        return Step::Failed(error_in(row));
    }
    if let Some(tag) = row["health"].as_str() {
        return Step::Failed(explain(EngineError::new(ErrorCode::FilesMissing, tag)));
    }
    let people = row["peers_live"].as_u64().unwrap_or(0);
    let activity = match state {
        "CHECKING" => "Checking files you already have".into(),
        _ if !row["resolving_secs"].is_null() => "Looking for people sharing this".into(),
        "DOWNLOADING" if people == 0 => "Looking for people sharing this".into(),
        "DOWNLOADING" if people == 1 => "Downloading from 1 person".into(),
        "DOWNLOADING" => format!("Downloading from {people} people"),
        _ => "Starting".into(),
    };
    Step::Working {
        activity,
        progress: progress(&row["progress_bytes"], &row["included_bytes"], &row["down_bps"], &row["eta_secs"]),
        title: row["name"].as_str().filter(|n| !n.is_empty()).map(String::from),
    }
}

fn file_step(engine: &MaglevEngine, id: &str, row: &Value) -> Step {
    if let Some(kind) = row["existing"]["kind"].as_str() {
        // The same file is kept, and a half-finished one is carried on with.
        let answer = if kind.eq_ignore_ascii_case("part") { "continue" } else { "keep" };
        let _ = engine.resolve_existing_download(id, answer);
    }
    if is_out_of_space(row) {
        return Step::Failed(explain(EngineError::new(ErrorCode::DiskFull, "")));
    }
    let activity = match row["state"].as_str().unwrap_or("") {
        "finished" => {
            let path = row["folder"].as_str().zip(row["name"].as_str()).map(|(f, n)| Path::new(f).join(n));
            let remark = if row["kept_existing"] == true { "You already have this" } else { "Finished" };
            return Step::Done { file: path.map(|p| p.to_string_lossy().into_owned()), remark };
        }
        "error" | "needs_link" => return Step::Failed(error_in(row)),
        "downloading" => "Downloading",
        "verifying" => "Checking the file",
        _ => "Starting",
    };
    Step::Working {
        activity: activity.into(),
        progress: progress(&row["downloaded"], &row["size"], &row["down_bps"], &row["eta"]),
        title: row["name"].as_str().map(String::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::AdvancedOption;

    #[test]
    fn knows_torrents_and_files_from_pages() {
        assert!(is_torrent("magnet:?xt=urn:btih:abc"));
        assert!(is_torrent("https://a.org/x/debian.iso.torrent?dl=1") && is_torrent(r"C:\My files\a.torrent"));
        assert!(looks_like_file("https://a.org/debian.iso") && looks_like_file("https://a.org/b.ZIP?x=1"));
        for page in ["https://a.org/watch?v=1", "https://a.zip", "https://a.org/clip.mp4", "https://a.org/v1.2/page"] {
            assert!(!looks_like_file(page) && !is_torrent(page), "{page}");
        }
    }

    #[test]
    fn reads_speeds() {
        assert_eq!(bytes_per_second("500K"), 512_000);
        assert_eq!(bytes_per_second("1.5m"), 1_572_864);
        assert_eq!(bytes_per_second(""), 0);
    }

    #[test]
    fn never_goes_around_a_proxy_quietly() {
        let with = |p: &str| JobOptions {
            advanced: vec![AdvancedOption { name: "--proxy".into(), values: vec![p.into()] }], ..Default::default()
        };
        assert_eq!(proxy_of(&JobOptions::default()).unwrap(), None);
        assert_eq!(proxy_of(&with("socks5://127.0.0.1:9050")).unwrap().unwrap(), "socks5://127.0.0.1:9050");
        assert!(proxy_of(&with("http://127.0.0.1:8080")).is_err());
    }
}
