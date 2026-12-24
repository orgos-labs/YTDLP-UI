pub mod args;
pub mod browser;
pub mod catalog;
pub mod cookies;
pub mod errors;
pub mod maglev;
pub mod probe;
pub mod process;
pub mod progress;
pub mod queue;
pub mod tools;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Semaphore;

use args::JobOptions;
use catalog::Catalog;
use errors::{Fix, Problem};
use maglev::{Kind, Maglev, Sharing};
use queue::{Job, NewJob, Queue, Update};
use tools::{Sources, Tool, ToolStatus, Tools};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    folder: String,
    max_parallel: usize,
    nightly: bool,
    /// "dark", "light" or "system".
    theme: String,
    notify: bool,
    share_after_done: bool,
    upload_limit: String,
    options: JobOptions,
}

impl Settings {
    fn sharing(&self) -> Sharing {
        Sharing { after_done: self.share_after_done, upload_limit: self.upload_limit.clone() }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            folder: String::new(),
            max_parallel: 3,
            nightly: false,
            theme: "dark".into(),
            notify: true,
            share_after_done: false,
            upload_limit: String::new(),
            options: JobOptions::default(),
        }
    }
}

struct App {
    tools: Arc<Tools>,
    queue: Arc<Queue>,
    maglev: Arc<Maglev>,
    default_folder: String,
    settings: Mutex<Settings>,
    settings_file: PathBuf,
    data_dir: PathBuf,
    probes: Mutex<HashMap<String, tokio::task::AbortHandle>>,
    /// Each link check starts a whole yt-dlp, so a long paste mustn't start them all at once.
    probe_slots: Arc<Semaphore>,
    installing: tokio::sync::Mutex<()>,
}

#[derive(Serialize)]
struct Snapshot {
    jobs: Vec<Job>,
    settings: Settings,
    /// What a fresh install starts with, so the window can mark what was changed.
    defaults: Settings,
}

#[tauri::command]
async fn snapshot(app: State<'_, App>) -> Result<Snapshot, String> {
    Ok(Snapshot {
        jobs: app.queue.jobs(),
        settings: app.settings.lock().unwrap().clone(),
        defaults: Settings { folder: app.default_folder.clone(), ..Default::default() },
    })
}

#[tauri::command]
async fn save_settings(app: State<'_, App>, settings: Settings) -> Result<(), String> {
    app.queue.set_max_parallel(settings.max_parallel.clamp(1, 10));
    let (maglev, sharing) = (app.maglev.clone(), settings.sharing());
    tauri::async_runtime::spawn_blocking(move || maglev.set_sharing(sharing));
    let mut current = app.settings.lock().unwrap();
    *current = settings;
    queue::write_json(&app.settings_file, &*current).map_err(|e| format!("Couldn't save your settings: {e}"))
}

#[tauri::command]
async fn tools_status(app: State<'_, App>) -> Result<Vec<ToolStatus>, String> {
    Ok(app.tools.status().await)
}

#[tauri::command]
async fn latest_ytdlp(app: State<'_, App>, nightly: bool) -> Result<String, String> {
    app.tools.latest_ytdlp(nightly).await
}

#[tauri::command]
async fn install_tool(handle: AppHandle, app: State<'_, App>, tool: Tool, nightly: bool) -> Result<(), String> {
    let _one_at_a_time = app.installing.lock().await;
    if app.queue.is_busy() {
        return Err("Wait for your downloads to finish, or stop them first.".into());
    }
    app.tools.install(tool, nightly, |p| { let _ = handle.emit("install", p); }).await
}

#[tauri::command]
async fn load_catalog(app: State<'_, App>) -> Result<Catalog, String> {
    catalog::load(&app.tools.ytdlp()?).await
}

#[tauri::command]
async fn probe_url(app: State<'_, App>, id: String, url: String, options: JobOptions) -> Result<probe::Preview, Problem> {
    let (tools, slots, maglev) = (app.tools.clone(), app.probe_slots.clone(), app.maglev.clone());
    let folder = app.settings.lock().unwrap().folder.clone();
    let task = tokio::spawn(async move {
        let _slot = slots.acquire_owned().await;
        check_link(&tools, maglev, url, options, folder).await
    });
    app.probes.lock().unwrap().insert(id.clone(), task.abort_handle());
    let result = task.await;
    app.probes.lock().unwrap().remove(&id);
    result.unwrap_or_else(|_| Err(Problem::new("Cancelled", "", Fix::Retry, "")))
}

/// Torrents and plain files go to Maglev, everything else to yt-dlp. A page yt-dlp finds nothing on may still be a file.
async fn check_link(tools: &Tools, maglev: Arc<Maglev>, url: String, options: JobOptions, folder: String) -> Result<probe::Preview, Problem> {
    let with_maglev = |kind: Kind| {
        let (maglev, url, options, folder) = (maglev.clone(), url.clone(), options.clone(), folder.clone());
        async move {
            tokio::task::spawn_blocking(move || maglev.check(&url, kind, &options, &folder)).await
                .unwrap_or_else(|e| Err(Problem::new("Couldn't read this link", "", Fix::Retry, &e.to_string())))
        }
    };
    if maglev::is_torrent(&url) {
        return with_maglev(Kind::Torrent).await;
    }
    let file_first = maglev::looks_like_file(&url);
    if file_first {
        if let Ok(found) = with_maglev(Kind::File).await {
            return Ok(found);
        }
    }
    match probe::probe(tools, &url, &options).await {
        Err(problem) if !file_first && url.starts_with("http") && problem.title == errors::NO_VIDEO => {
            with_maglev(Kind::File).await.or(Err(problem))
        }
        other => other,
    }
}

/// Dropping the task also ends its yt-dlp.
#[tauri::command]
async fn cancel_probe(app: State<'_, App>, id: String, url: String) -> Result<(), String> {
    if let Some(task) = app.probes.lock().unwrap().remove(&id) {
        task.abort();
        let maglev = app.maglev.clone();
        tauri::async_runtime::spawn_blocking(move || maglev.cancel_check(&url));
    }
    Ok(())
}

fn with_folder(app: &App, options: &mut JobOptions) {
    options.folder = app.settings.lock().unwrap().folder.clone();
}

#[tauri::command]
async fn add_jobs(app: State<'_, App>, mut jobs: Vec<NewJob>) -> Result<(), String> {
    jobs.iter_mut().for_each(|j| with_folder(&app, &mut j.options));
    app.queue.add(jobs)
}

#[tauri::command]
async fn stop_jobs(app: State<'_, App>, ids: Vec<String>) -> Result<(), String> {
    app.queue.stop(&ids);
    Ok(())
}

#[tauri::command]
async fn resume_jobs(app: State<'_, App>, ids: Vec<String>, login: Option<JobOptions>) -> Result<(), String> {
    app.queue.resume(&ids, login.as_ref());
    Ok(())
}

#[tauri::command]
async fn remove_jobs(app: State<'_, App>, ids: Vec<String>) -> Result<(), String> {
    app.queue.remove(&ids);
    Ok(())
}

#[tauri::command]
async fn job_log(app: State<'_, App>, id: String) -> Result<Vec<String>, String> {
    Ok(app.queue.log(&id))
}

#[tauri::command]
async fn preview_command(app: State<'_, App>, url: String, mut options: JobOptions) -> Result<String, String> {
    with_folder(&app, &mut options);
    args::build(&options, &app.queue.archive()).map(|b| args::preview(&b, &url))
}

/// Runs one of yt-dlp's "show me information" options and returns what it printed.
#[tauri::command]
async fn run_lookup(app: State<'_, App>, name: String, url: String, options: JobOptions) -> Result<String, String> {
    if !catalog::is_lookup(&name) {
        return Err("That option can't be run on its own.".into());
    }
    let mut built = args::Built::default();
    args::login(&options, &mut built)?;
    let mut all: Vec<String> = ["--ignore-config", "--encoding", "utf-8", "--color", "never", "--no-playlist"].map(String::from).to_vec();
    all.extend(app.tools.location_args());
    all.append(&mut built.args);
    all.push(name.clone());
    let stdin = built.stdin();
    if stdin.is_some() {
        all.extend(["--config-locations".into(), "-".into()]);
    }
    if catalog::lookup_needs_url(&name) {
        if url.trim().is_empty() {
            return Err("Paste a link first.".into());
        }
        all.extend(["--".into(), url]);
    }
    let out = process::capture(&app.tools.ytdlp()?, &all, stdin.as_deref(), Duration::from_secs(120)).await
        .map_err(|e| format!("Couldn't run yt-dlp: {e}"))?;
    let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).trim().to_string()).join("\n");
    const LIMIT: usize = 500_000;
    Ok(match text.char_indices().nth(LIMIT) {
        Some((end, _)) => format!("{}\n… cut here because the output is very long.", &text[..end]),
        None => text.trim().to_string(),
    })
}

/// Saves pasted cookies where yt-dlp can read them and returns the file's path.
#[tauri::command]
async fn save_cookies(app: State<'_, App>, text: String) -> Result<String, String> {
    let file = app.settings_file.with_file_name("cookies.txt");
    std::fs::write(&file, cookies::tidy(&text)?).map_err(|e| format!("Couldn't save the cookies: {e}"))?;
    Ok(file.to_string_lossy().into_owned())
}

fn saved_file(app: &App, id: &str) -> Result<PathBuf, String> {
    let file = app.queue.jobs().into_iter().find(|j| j.id == id).and_then(|j| j.file).ok_or("There's no file yet.")?;
    let path = PathBuf::from(file);
    if path.exists() { Ok(path) } else { Err("The file has been moved or deleted.".into()) }
}

#[tauri::command]
async fn open_file(app: State<'_, App>, id: String) -> Result<(), String> {
    // Downloaded programs are only ever shown in their folder, never started from here.
    if app.queue.jobs().iter().any(|j| j.id == id && j.kind != Kind::Video) {
        return Err("Open this from its folder.".into());
    }
    tauri_plugin_opener::open_path(saved_file(&app, &id)?, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
async fn show_file(app: State<'_, App>, id: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(saved_file(&app, &id)?).map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_folder(app: State<'_, App>) -> Result<(), String> {
    let folder = app.settings.lock().unwrap().folder.clone();
    std::fs::create_dir_all(&folder).map_err(|e| format!("Couldn't open the folder: {e}"))?;
    tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtensionStatus {
    connected: bool,
    /// The folder Chrome, Edge and Brave load, if this copy of the app came with it.
    chrome: Option<String>,
    /// The file Firefox loads.
    firefox: Option<String>,
}

/// Where the extension was installed, written the way a file window takes it.
fn extension_path(handle: &AppHandle, browser: &str) -> Option<PathBuf> {
    let folder = handle.path().resource_dir().ok()?.join("extension").join(browser);
    folder.join("manifest.json").is_file().then_some(folder)
}
fn typed(path: PathBuf) -> String {
    if !cfg!(windows) {
        return path.to_string_lossy().into_owned();
    }
    let path = path.to_string_lossy().replace('/', "\\");
    path.strip_prefix(r"\\?\").map(String::from).unwrap_or(path)
}

#[tauri::command]
async fn extension_status(handle: AppHandle, app: State<'_, App>) -> Result<ExtensionStatus, String> {
    Ok(ExtensionStatus {
        connected: browser::is_connected(&app.data_dir),
        chrome: extension_path(&handle, "chrome").map(typed),
        firefox: extension_path(&handle, "firefox").map(|f| typed(f.join("manifest.json"))),
    })
}

#[tauri::command]
async fn connect_browsers(app: State<'_, App>, on: bool) -> Result<(), String> {
    let done = if on { browser::connect(&app.data_dir) } else { browser::disconnect(&app.data_dir) };
    done.map_err(|e| format!("Couldn't change the browser connection: {e}"))
}

/// Links the extension has sent since the last time the window asked.
#[tauri::command]
async fn take_links(app: State<'_, App>) -> Result<Vec<String>, String> {
    Ok(browser::take(&app.data_dir))
}

/// Shows the open window in front of the others, or flashes its taskbar button if Windows doesn't allow that.
///
/// Tauri's own `set_focus` fakes an Alt key press when it's refused. That key goes to whatever program is in use, which
/// makes Windows beep and can open that program's menu.
fn bring_forward(window: &tauri::WebviewWindow) {
    if !window.is_visible().unwrap_or(false) {
        return; // Still starting. It comes to the front by itself.
    }
    let _ = window.unminimize();
    #[cfg(windows)]
    let shown = window.hwnd().is_ok_and(|handle| {
        // SAFETY: the handle belongs to a window that is still open.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(handle.0) != 0 }
    });
    #[cfg(not(windows))]
    let shown = window.set_focus().is_ok();
    if !shown {
        let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
    }
}

pub fn run() {
    let context = tauri::generate_context!();
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    if browser::called_by_browser(&args) {
        // The browser started this copy only to hand over a link. It must not open a window of its own.
        if let Some(data) = dirs::data_local_dir() {
            browser::serve(&data.join(&context.config().identifier), std::io::stdin(), std::io::stdout(), browser::open_app);
        }
        return;
    }
    tauri::Builder::default()
        // Two copies would overwrite each other's saved queue.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                bring_forward(&window);
                let _ = app.emit("links-waiting", ());
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let settings_file = data.join("settings.json");
            // The app may have moved since the browsers were connected, for example after an update.
            if browser::is_connected(&data) {
                if let Err(e) = browser::connect(&data) {
                    eprintln!("couldn't refresh the browser connection: {e}");
                }
            }
            let mut settings: Settings = queue::read_json(&settings_file);
            let downloads = app.path().download_dir().or_else(|_| app.path().home_dir())?;
            let default_folder = downloads.to_string_lossy().into_owned();
            if settings.folder.is_empty() {
                settings.folder = default_folder.clone();
            }

            let tools = Arc::new(Tools::new(data.join("tools"), Sources::default()));
            let (inbox_app, inbox_data) = (app.handle().clone(), data.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if browser::has_waiting(&inbox_data) {
                        let _ = inbox_app.emit("links-waiting", ());
                    }
                }
            });

            let maglev = Arc::new(Maglev::new(&data));
            maglev.set_sharing(settings.sharing());
            let handle = app.handle().clone();
            let queue = Queue::new(&data, tools.clone(), maglev.clone(), settings.max_parallel, Box::new(move |update| {
                let _ = match update {
                    Update::One(job) => handle.emit("job", job),
                    Update::All(jobs) => handle.emit("jobs", jobs),
                };
            }));
            app.manage(App {
                tools,
                queue,
                maglev,
                default_folder,
                settings: Mutex::new(settings),
                settings_file,
                data_dir: data,
                probes: Mutex::default(),
                probe_slots: Arc::new(Semaphore::new(3)),
                installing: tokio::sync::Mutex::new(()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot, save_settings, tools_status, latest_ytdlp, install_tool, load_catalog, probe_url, cancel_probe,
            add_jobs, stop_jobs, resume_jobs, remove_jobs, job_log, preview_command, run_lookup, open_file, show_file,
            open_folder, save_cookies, extension_status, connect_browsers, take_links
        ])
        .build(context)
        .expect("error while starting the app")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<App>().maglev.shutdown();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Files written by version 0.1, before themes, torrents and the new settings pages.
    #[test]
    fn loads_everything_the_first_version_saved() {
        let s: Settings = serde_json::from_str(include_str!("../tests/fixtures/settings-0.1.json")).unwrap();
        assert_eq!((s.max_parallel, s.options.quality.as_str(), s.options.advanced.len()), (2, "1080", 3));
        assert_eq!((s.theme.as_str(), s.notify), ("dark", true));
        let jobs: Vec<Job> = serde_json::from_str(include_str!("../tests/fixtures/queue-0.1.json")).unwrap();
        assert_eq!((jobs[0].title.as_str(), jobs[0].kind), ("Old job", Kind::Video));
    }
}
