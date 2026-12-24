//! Links sent by the browser extension (the `extension` folder).
//!
//! There is no open port. The browser starts this program itself, only for our own extension, and passes one link
//! through its input. That copy leaves the link in a folder, opens the app, answers, and ends. If the app is already
//! open, opening it again only brings it forward and tells it to look in the folder. Windows drops that message when the
//! app is too busy to answer, so the app also looks by itself every second.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const HOST: &str = "com.ytdlpui.link";
const CHROME_ID: &str = "johnigceonhcghmjjhpiacpdhibdjnaj";
const FIREFOX_ID: &str = "send@ytdlpui.app";

const LONGEST_MESSAGE: u32 = 64 * 1024;
const LONGEST_LINK: usize = 16_000;
/// Links nobody has looked at yet. More than this means something is misbehaving.
const MOST_WAITING: usize = 200;

/// Chrome passes the extension's address first. Firefox passes our manifest file, then the extension's id.
pub fn called_by_browser(args: &[String]) -> bool {
    let arg = |i: usize| args.get(i).map_or("", String::as_str);
    arg(1) == format!("chrome-extension://{CHROME_ID}/") || (arg(1).ends_with(".json") && arg(2) == FIREFOX_ID)
}

/// Web and magnet links only. Files on this computer are never accepted from a browser.
fn is_link(link: &str) -> bool {
    let start = link.get(..8).unwrap_or(link).to_lowercase();
    link.len() <= LONGEST_LINK
        && ["http://", "https://", "magnet:?"].iter().any(|s| start.starts_with(s) && link.len() > s.len())
        && !link.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn inbox(data: &Path) -> PathBuf {
    data.join("inbox")
}

/// Answers one message from the browser: its length in four bytes, then JSON.
pub fn serve(data: &Path, mut input: impl Read, mut output: impl Write, open_app: impl FnOnce() -> io::Result<()>) {
    let answer = match read_link(&mut input).and_then(|link| leave(data, &link)).and_then(|()| open_app()) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
    .to_string();
    let _ = output.write_all(&(answer.len() as u32).to_ne_bytes());
    let _ = output.write_all(answer.as_bytes());
    let _ = output.flush();
}

fn read_link(input: &mut impl Read) -> io::Result<String> {
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let mut size = [0u8; 4];
    input.read_exact(&mut size)?;
    let size = u32::from_ne_bytes(size);
    if size > LONGEST_MESSAGE {
        return Err(bad("The message is too long."));
    }
    let mut message = vec![0u8; size as usize];
    input.read_exact(&mut message)?;
    let message: Value = serde_json::from_slice(&message)?;
    message["url"].as_str().filter(|l| is_link(l)).map(String::from).ok_or_else(|| bad("That isn't a link."))
}

fn leave(data: &Path, link: &str) -> io::Result<()> {
    let folder = inbox(data);
    std::fs::create_dir_all(&folder)?;
    if std::fs::read_dir(&folder)?.count() >= MOST_WAITING {
        return Err(io::Error::other("Too many links are waiting."));
    }
    // Names sort by time, and the rename means a half-written link is never read.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let name = format!("{now:039}-{}", uuid::Uuid::new_v4());
    let half = folder.join(format!("{name}.part"));
    std::fs::write(&half, link)?;
    std::fs::rename(half, folder.join(format!("{name}.link")))
}

fn waiting(data: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(inbox(data)).into_iter().flatten().flatten()
        .map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "link"))
}

pub fn has_waiting(data: &Path) -> bool {
    waiting(data).next().is_some()
}

/// Hands over the waiting links, oldest first, and empties the folder.
pub fn take(data: &Path) -> Vec<String> {
    let mut files: Vec<PathBuf> = waiting(data).collect();
    files.sort();
    let read = |file: PathBuf| {
        let link = std::fs::read_to_string(&file).ok();
        let _ = std::fs::remove_file(file);
        link.filter(|l| is_link(l))
    };
    files.into_iter().filter_map(read).collect()
}

/// This program. An AppImage runs from a folder that is gone afterwards, so there it's the AppImage file itself.
fn program() -> io::Result<PathBuf> {
    match std::env::var_os("APPIMAGE").filter(|_| cfg!(target_os = "linux")) {
        Some(file) => Ok(file.into()),
        None => std::env::current_exe(),
    }
}

/// Opens the app, or brings the open one forward.
pub fn open_app() -> io::Result<()> {
    let start = |flags: u32| {
        let mut app = std::process::Command::new(program()?);
        app.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut app, flags);
        #[cfg(not(windows))]
        let _ = flags;
        app.spawn().map(|_| ())
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
        use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
        use windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB;
        use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
        // The app would otherwise hold the browser's end of this conversation open for as long as it runs.
        for pipe in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: changes a flag on this program's own handles. A missing one is refused without harm.
            unsafe { SetHandleInformation(GetStdHandle(pipe), HANDLE_FLAG_INHERIT, 0) };
        }
        // SAFETY: takes no pointers. It lets the app's window come in front of the browser.
        unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        // The browser ends everything this copy started unless it is told to stand on its own.
        start(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| start(0))
    }
    #[cfg(not(windows))]
    start(0)
}

fn manifests(data: &Path) -> [PathBuf; 2] {
    ["chrome.json", "firefox.json"].map(|name| data.join("browser").join(name))
}

pub fn is_connected(data: &Path) -> bool {
    manifests(data).iter().all(|m| m.is_file())
}

/// Tells the browsers which program may receive links and which extension may send them.
pub fn connect(data: &Path) -> io::Result<()> {
    let exe = program()?;
    let [chrome, firefox] = manifests(data);
    std::fs::create_dir_all(data.join("browser"))?;
    let about = |allowed: (&str, String)| {
        let mut manifest = json!({ "name": HOST, "description": "Receives links for yt-dlp UI", "path": exe, "type": "stdio" });
        manifest[allowed.0] = json!([allowed.1]);
        manifest.to_string()
    };
    std::fs::write(&chrome, about(("allowed_origins", format!("chrome-extension://{CHROME_ID}/"))))?;
    std::fs::write(&firefox, about(("allowed_extensions", FIREFOX_ID.into())))?;
    registry::add(&chrome, &firefox)
}

pub fn disconnect(data: &Path) -> io::Result<()> {
    registry::remove()?;
    for file in manifests(data) {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(windows)]
mod registry {
    use super::*;
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    /// Opera reads Chrome's list. `uninstall.nsh` removes the same keys.
    pub const CHROME_LIKE: [&str; 5] =
        [r"Google\Chrome", r"Microsoft\Edge", r"BraveSoftware\Brave-Browser", "Chromium", "Vivaldi"];
    pub const FIREFOX: &str = "Mozilla";

    pub fn key(browser: &str) -> String {
        format!(r"Software\{browser}\NativeMessagingHosts\{HOST}")
    }

    pub fn add(chrome: &Path, firefox: &Path) -> io::Result<()> {
        let each = CHROME_LIKE.iter().map(|b| (*b, chrome)).chain([(FIREFOX, firefox)]);
        for (browser, manifest) in each {
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(key(browser))?;
            key.set_value("", &manifest.as_os_str())?;
        }
        Ok(())
    }

    pub fn remove() -> io::Result<()> {
        for browser in CHROME_LIKE.iter().chain([&FIREFOX]) {
            match RegKey::predef(HKEY_CURRENT_USER).delete_subkey(key(browser)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}

/// macOS and Linux browsers look for the manifest in a folder of their own.
#[cfg(unix)]
mod registry {
    use super::*;

    /// Each browser's settings folder, below the user's, and whether it's Firefox.
    #[cfg(target_os = "macos")]
    const BROWSERS: [(&str, bool); 6] = [
        ("Library/Application Support/Google/Chrome", false),
        ("Library/Application Support/Microsoft Edge", false),
        ("Library/Application Support/BraveSoftware/Brave-Browser", false),
        ("Library/Application Support/Chromium", false),
        ("Library/Application Support/Vivaldi", false),
        ("Library/Application Support/Mozilla", true),
    ];
    #[cfg(not(target_os = "macos"))]
    const BROWSERS: [(&str, bool); 6] = [
        (".config/google-chrome", false),
        (".config/microsoft-edge", false),
        (".config/BraveSoftware/Brave-Browser", false),
        (".config/chromium", false),
        (".config/vivaldi", false),
        (".mozilla", true),
    ];

    fn file(home: &Path, browser: &str, firefox: bool) -> PathBuf {
        let folder = if firefox && !cfg!(target_os = "macos") { "native-messaging-hosts" } else { "NativeMessagingHosts" };
        home.join(browser).join(folder).join(format!("{HOST}.json"))
    }

    fn home() -> io::Result<PathBuf> {
        dirs::home_dir().ok_or_else(|| io::Error::other("Your home folder wasn't found."))
    }

    pub fn add(chrome: &Path, firefox: &Path) -> io::Result<()> {
        add_in(&home()?, chrome, firefox)
    }

    /// Only for browsers that are there, so no empty folders are left behind.
    pub fn add_in(home: &Path, chrome: &Path, firefox: &Path) -> io::Result<()> {
        for (browser, is_firefox) in BROWSERS.iter().filter(|(b, _)| home.join(b).is_dir()) {
            let target = file(home, browser, *is_firefox);
            std::fs::create_dir_all(target.parent().unwrap_or(home))?;
            std::fs::copy(if *is_firefox { firefox } else { chrome }, target)?;
        }
        Ok(())
    }

    pub fn remove() -> io::Result<()> {
        remove_in(&home()?)
    }

    pub fn remove_in(home: &Path) -> io::Result<()> {
        for (browser, is_firefox) in BROWSERS {
            match std::fs::remove_file(file(home, browser, is_firefox)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn adds_only_to_browsers_that_are_there() {
        let home = tempfile::tempdir().unwrap();
        let (chrome, firefox) = (home.path().join("c.json"), home.path().join("f.json"));
        std::fs::write(&chrome, "chrome").unwrap();
        std::fs::write(&firefox, "firefox").unwrap();
        for (browser, _) in [BROWSERS[2], BROWSERS[5]] {
            std::fs::create_dir_all(home.path().join(browser)).unwrap();
        }
        add_in(home.path(), &chrome, &firefox).unwrap();
        let read = |i: usize| std::fs::read_to_string(file(home.path(), BROWSERS[i].0, BROWSERS[i].1)).ok();
        assert_eq!((read(0), read(2).as_deref(), read(5).as_deref()), (None, Some("chrome"), Some("firefox")));
        assert!(!home.path().join(BROWSERS[0].0).exists());
        remove_in(home.path()).unwrap();
        assert_eq!((read(2), read(5)), (None, None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(data: &Path, message: &[u8], opened: &mut bool) -> Value {
        let mut input = (message.len() as u32).to_ne_bytes().to_vec();
        input.extend(message);
        let mut output = vec![];
        serve(data, input.as_slice(), &mut output, || {
            *opened = true;
            Ok(())
        });
        let (size, body) = output.split_at(4);
        assert_eq!(u32::from_ne_bytes(size.try_into().unwrap()) as usize, body.len());
        serde_json::from_slice(body).unwrap()
    }

    #[test]
    fn keeps_links_in_order_until_they_are_taken() {
        let dir = tempfile::tempdir().unwrap();
        let links = ["https://a.com/1?x=%E0%B9%84&y=2#z".to_string(), "magnet:?xt=urn:btih:abc&dn=a".into(), format!("https://a.com/{}", "x".repeat(9_000))];
        for link in &links {
            let mut opened = false;
            assert_eq!(talk(dir.path(), json!({ "url": link }).to_string().as_bytes(), &mut opened), json!({ "ok": true }));
            assert!(opened);
        }
        assert!(has_waiting(dir.path()));
        assert_eq!(take(dir.path()), links);
        assert!(take(dir.path()).is_empty() && !has_waiting(dir.path()));
    }

    #[test]
    fn refuses_anything_else() {
        let dir = tempfile::tempdir().unwrap();
        let long = json!({ "url": format!("https://a.com/{}", "x".repeat(20_000)) }).to_string();
        for bad in [r#"{"url":"file:///C:/a.torrent"}"#, r#"{"url":"C:\\a.torrent"}"#, r#"{"url":"--exec calc"}"#, r#"{"url":"https://"}"#,
            r#"{"url":"https://a.com/\nx"}"#, r#"{"url":5}"#, "{}", "not json", "", &long] {
            let mut opened = false;
            assert_eq!(talk(dir.path(), bad.as_bytes(), &mut opened)["ok"], false, "{bad:.60}");
            assert!(!opened);
        }
        let mut output = vec![];
        serve(dir.path(), u32::MAX.to_ne_bytes().as_slice(), &mut output, || panic!());
        assert!(String::from_utf8_lossy(&output).contains("too long"));
        assert!(take(dir.path()).is_empty());
    }

    #[test]
    fn checks_links_again_when_reading_them() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(inbox(dir.path())).unwrap();
        std::fs::write(inbox(dir.path()).join("1.link"), r"C:\a.torrent").unwrap();
        std::fs::write(inbox(dir.path()).join("2.part"), "https://a.com/half").unwrap();
        assert!(take(dir.path()).is_empty());
    }

    #[test]
    fn only_answers_our_own_extension() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(called_by_browser(&args(&["app", &format!("chrome-extension://{CHROME_ID}/"), "--parent-window=0"])));
        assert!(called_by_browser(&args(&["app", r"C:\x\firefox.json", FIREFOX_ID])));
        for other in [&["app"][..], &["app", "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"], &["app", r"C:\x\firefox.json", "other@x"], &["app", "https://a.com"]] {
            assert!(!called_by_browser(&args(other)));
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_uninstaller_removes_every_key() {
        let script = include_str!("../uninstall.nsh");
        for browser in registry::CHROME_LIKE.iter().chain([&registry::FIREFOX]) {
            assert!(script.contains(&format!("\"{}\"", registry::key(browser))), "{browser}");
        }
    }
}
