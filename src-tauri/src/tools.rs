//! Finds, installs and updates yt-dlp, ffmpeg and Deno.
//!
//! The app's own copies win over ones already on the computer. Every download is checked against
//! the checksum published with the official release before it is used.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::process;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Ytdlp,
    Ffmpeg,
    Deno,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::Ytdlp, Tool::Ffmpeg, Tool::Deno];

    fn programs(self) -> &'static [&'static str] {
        match self {
            Tool::Ytdlp => &["yt-dlp"],
            Tool::Ffmpeg => &["ffmpeg", "ffprobe"],
            Tool::Deno => &["deno"],
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub tool: Tool,
    /// "app", "system" or "missing".
    pub source: &'static str,
    pub path: Option<String>,
    pub version: Option<String>,
    /// How to get it yourself, on systems where the app can't install it.
    pub by_hand: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub tool: Tool,
    pub done: u64,
    pub total: Option<u64>,
}

/// Where releases come from. Tests point these at a local server.
#[derive(Clone)]
pub struct Sources {
    pub ytdlp: String,
    pub ytdlp_nightly: String,
    pub ffmpeg: String,
    pub deno: String,
}

impl Default for Sources {
    fn default() -> Self {
        let latest = |repo: &str| format!("https://github.com/{repo}/releases/latest");
        Sources {
            ytdlp: latest("yt-dlp/yt-dlp"),
            ytdlp_nightly: latest("yt-dlp/yt-dlp-nightly-builds"),
            ffmpeg: latest("yt-dlp/FFmpeg-Builds"),
            deno: latest("denoland/deno"),
        }
    }
}

pub struct Tools {
    dir: PathBuf,
    sources: Sources,
    versions: Mutex<HashMap<(PathBuf, SystemTime), String>>,
}

const EXE: &str = std::env::consts::EXE_SUFFIX;

impl Tools {
    pub fn new(dir: PathBuf, sources: Sources) -> Self {
        Tools { dir, sources, versions: Mutex::default() }
    }

    /// The program's path, and whether it's the app's own copy.
    pub fn find(&self, tool: Tool) -> Option<(PathBuf, bool)> {
        let complete = |dir: &Path| tool.programs().iter().all(|p| dir.join(format!("{p}{EXE}")).is_file());
        let main = format!("{}{EXE}", tool.programs()[0]);
        if complete(&self.dir) {
            return Some((self.dir.join(main), true));
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let found = std::env::split_paths(&path).chain(usual_folders()).find(|dir| dir.is_absolute() && complete(dir));
        found.map(|dir| (dir.join(main), false))
    }

    pub fn ytdlp(&self) -> Result<PathBuf, String> {
        self.find(Tool::Ytdlp).map(|(path, _)| path).ok_or_else(|| "yt-dlp isn't installed. Install it from Settings, under Updates.".into())
    }

    /// Arguments that point yt-dlp at the other tools.
    pub fn location_args(&self) -> Vec<String> {
        let mut args = vec![];
        if let Some((path, _)) = self.find(Tool::Ffmpeg) {
            let dir = path.parent().unwrap_or(&path);
            args.extend(["--ffmpeg-location".into(), dir.to_string_lossy().into_owned()]);
        }
        if let Some((path, _)) = self.find(Tool::Deno) {
            args.extend(["--js-runtimes".into(), format!("deno:{}", path.to_string_lossy())]);
        }
        args
    }

    pub async fn status(&self) -> Vec<ToolStatus> {
        let one = |tool| async move {
            let Some((path, own)) = self.find(tool) else {
                return ToolStatus { tool, source: "missing", path: None, version: None, by_hand: by_hand(tool) };
            };
            ToolStatus {
                tool,
                source: if own { "app" } else { "system" },
                version: self.version(tool, &path).await,
                path: Some(path.to_string_lossy().into_owned()),
                by_hand: by_hand(tool),
            }
        };
        let (a, b, c) = tokio::join!(one(Tool::ALL[0]), one(Tool::ALL[1]), one(Tool::ALL[2]));
        vec![a, b, c]
    }

    async fn version(&self, tool: Tool, path: &Path) -> Option<String> {
        let key = (path.to_path_buf(), std::fs::metadata(path).ok()?.modified().ok()?);
        if let Some(v) = self.versions.lock().unwrap().get(&key) {
            return Some(v.clone());
        }
        let flag = if tool == Tool::Ffmpeg { "-version" } else { "--version" };
        let out = process::capture(path, &[flag.into()], None, Duration::from_secs(20)).await.ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let first = text.lines().next()?.trim();
        let version = match tool {
            Tool::Ytdlp => first,
            Tool::Ffmpeg => first.strip_prefix("ffmpeg version ")?.split(' ').next()?,
            Tool::Deno => first.strip_prefix("deno ")?.split(' ').next()?,
        }
        .to_string();
        self.versions.lock().unwrap().insert(key, version.clone());
        Some(version)
    }

    fn ytdlp_source(&self, nightly: bool) -> &str {
        if nightly { &self.sources.ytdlp_nightly } else { &self.sources.ytdlp }
    }

    /// The newest yt-dlp version, read from where the "latest release" page redirects.
    pub async fn latest_ytdlp(&self, nightly: bool) -> Result<String, String> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(offline)?;
        let answer = client.head(self.ytdlp_source(nightly)).send().await.map_err(offline)?;
        answer
            .headers()
            .get("location")
            .and_then(|l| l.to_str().ok())
            .and_then(|l| l.rsplit_once("/tag/"))
            .map(|(_, tag)| tag.to_string())
            .ok_or_else(|| "GitHub didn't say which version is newest.".into())
    }

    pub async fn install(&self, tool: Tool, nightly: bool, on_progress: impl Fn(InstallProgress)) -> Result<(), String> {
        let (file, sums) = release_file(tool, std::env::consts::OS, std::env::consts::ARCH)
            .ok_or_else(|| by_hand(tool).unwrap_or("The app can't install this on your computer.").to_string())?;
        let (file, sums) = (file.as_str(), sums.as_str());
        let base = match tool {
            Tool::Ytdlp => self.ytdlp_source(nightly),
            Tool::Ffmpeg => &self.sources.ffmpeg,
            Tool::Deno => &self.sources.deno,
        };
        std::fs::create_dir_all(&self.dir).map_err(disk)?;
        let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30)).build().map_err(offline)?;

        let sums = client.get(format!("{base}/download/{sums}")).send().await
            .and_then(|r| r.error_for_status()).map_err(offline)?.text().await.map_err(offline)?;
        let expected = find_checksum(&sums, file).ok_or("The release has no checksum, so it wasn't installed.")?;

        // Deleted automatically on every early return.
        let download = TempFile(self.dir.join(format!("{file}.download")));
        let answer = client.get(format!("{base}/download/{file}")).send().await
            .and_then(|r| r.error_for_status()).map_err(offline)?;
        let total = answer.content_length();
        let mut out = tokio::fs::File::create(&download.0).await.map_err(disk)?;
        let (mut hash, mut done, mut shown) = (Sha256::new(), 0u64, 0u64);
        let mut stream = answer.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(offline)?;
            hash.update(&chunk);
            out.write_all(&chunk).await.map_err(disk)?;
            done += chunk.len() as u64;
            if done - shown > 512 * 1024 || Some(done) == total {
                shown = done;
                on_progress(InstallProgress { tool, done, total });
            }
        }
        out.flush().await.map_err(disk)?;
        drop(out);

        let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if actual != expected {
            return Err("The download didn't match its published checksum, so it wasn't installed. Try again.".into());
        }

        let dir = self.dir.clone();
        tokio::task::spawn_blocking(move || {
            if tool == Tool::Ytdlp {
                return replace(&download.0, &dir.join(format!("yt-dlp{EXE}")));
            }
            unzip(&download.0, &dir, tool.programs())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(disk)
    }
}

fn offline(e: reqwest::Error) -> String {
    match e.status() {
        Some(code) => format!("The download server answered with {code}. Try again later."),
        None => "Couldn't reach the download server. Check your internet connection.".into(),
    }
}

fn disk(e: io::Error) -> String {
    format!("Couldn't save the file: {e}")
}

struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Handles "hash  name" lists and the PowerShell layout Deno publishes ("Hash : ABC…").
fn find_checksum(text: &str, file: &str) -> Option<String> {
    let is_hash = |w: &&str| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit());
    let listed = text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let hash = words.next().filter(is_hash)?;
        (words.next()?.trim_start_matches('*') == file).then_some(hash)
    });
    let labelled = || {
        text.lines().find_map(|line| {
            let (label, value) = line.split_once(':')?;
            (label.trim() == "Hash").then_some(value.trim()).filter(is_hash)
        })
    };
    listed.or_else(labelled).map(str::to_lowercase)
}

/// The download and its checksum list for this kind of computer, or nothing if there is no official one.
fn release_file(tool: Tool, os: &str, arch: &str) -> Option<(String, String)> {
    let ytdlp = |file: &str| Some((file.to_string(), "SHA2-256SUMS".to_string()));
    match (tool, os, arch) {
        (Tool::Ytdlp, "windows", "x86_64") => ytdlp("yt-dlp.exe"),
        (Tool::Ytdlp, "macos", _) => ytdlp("yt-dlp_macos"),
        (Tool::Ytdlp, "linux", "x86_64") => ytdlp("yt-dlp_linux"),
        (Tool::Ytdlp, "linux", "aarch64") => ytdlp("yt-dlp_linux_aarch64"),
        (Tool::Ffmpeg, "windows", "x86_64") => Some(("ffmpeg-master-latest-win64-gpl.zip".into(), "checksums.sha256".into())),
        (Tool::Deno, _, "x86_64" | "aarch64") => {
            let system = match os {
                "windows" if arch == "x86_64" => "pc-windows-msvc",
                "macos" => "apple-darwin",
                "linux" => "unknown-linux-gnu",
                _ => return None,
            };
            let file = format!("deno-{arch}-{system}.zip");
            Some((file.clone(), format!("{file}.sha256sum")))
        }
        _ => None,
    }
}

fn by_hand(tool: Tool) -> Option<&'static str> {
    if release_file(tool, std::env::consts::OS, std::env::consts::ARCH).is_some() {
        return None;
    }
    Some(match (tool, std::env::consts::OS) {
        (Tool::Ffmpeg, "macos") => "Install Homebrew from brew.sh, then run \"brew install ffmpeg\" in Terminal.",
        (Tool::Ffmpeg, "linux") => "Install ffmpeg with your system's software app or package manager.",
        _ => "Install it yourself.",
    })
}

/// Apps opened from the desktop often get a shorter PATH than the terminal, so look where tools usually are.
fn usual_folders() -> Vec<PathBuf> {
    if cfg!(windows) {
        return vec![];
    }
    let home = dirs::home_dir().map(|h| [h.join(".local/bin"), h.join(".deno/bin")]);
    ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from).into_iter().chain(home.into_iter().flatten()).collect()
}

/// Windows can't overwrite a running program but can rename it, so the old copy steps aside.
fn replace(new: &Path, target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755))?;
    }
    let old = target.with_extension("old");
    let _ = std::fs::remove_file(&old);
    if target.exists() {
        std::fs::rename(target, &old)?;
    }
    if let Err(e) = std::fs::rename(new, target) {
        let _ = std::fs::rename(&old, target);
        return Err(e);
    }
    let _ = std::fs::remove_file(&old);
    Ok(())
}

/// Takes only the named programs out of the archive. Paths inside the archive are ignored.
fn unzip(archive: &Path, dir: &Path, programs: &[&str]) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive)?)?;
    let mut ready = vec![];
    for program in programs {
        let name = format!("{program}{EXE}");
        let inside = zip.file_names().find(|n| n.rsplit('/').next() == Some(&name)).map(String::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{name} wasn't in the download")))?;
        let temp = TempFile(dir.join(format!("{name}.new")));
        io::copy(&mut zip.by_name(&inside)?, &mut std::fs::File::create(&temp.0)?)?;
        ready.push((temp, dir.join(name)));
    }
    ready.iter().try_for_each(|(temp, target)| replace(&temp.0, target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_right_download_for_each_computer() {
        let file = |tool, os, arch| release_file(tool, os, arch).map(|(file, _)| file);
        assert_eq!(file(Tool::Ytdlp, "macos", "aarch64").unwrap(), "yt-dlp_macos");
        assert_eq!(file(Tool::Ytdlp, "linux", "aarch64").unwrap(), "yt-dlp_linux_aarch64");
        assert_eq!(file(Tool::Deno, "macos", "aarch64").unwrap(), "deno-aarch64-apple-darwin.zip");
        assert_eq!(file(Tool::Deno, "linux", "x86_64").unwrap(), "deno-x86_64-unknown-linux-gnu.zip");
        assert_eq!(file(Tool::Ffmpeg, "macos", "aarch64"), None);
        assert_eq!(file(Tool::Ytdlp, "freebsd", "x86_64"), None);
    }

    #[test]
    fn reads_both_checksum_layouts() {
        let (a, b) = ("a".repeat(64), "B".repeat(64));
        let list = format!("{b}  yt-dlp_x86.exe\n{a}  yt-dlp.exe\n");
        assert_eq!(find_checksum(&list, "yt-dlp.exe"), Some(a));
        let deno = format!("\nAlgorithm : SHA256\nHash      : {b}\nPath      : C:\\a\\deno.zip\n");
        assert_eq!(find_checksum(&deno, "deno.zip"), Some("b".repeat(64)));
        assert_eq!(find_checksum("nothing here", "x"), None);
    }
}
