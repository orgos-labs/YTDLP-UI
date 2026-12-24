//! Starting yt-dlp and stopping it for real.
//!
//! The official yt-dlp.exe unpacks itself and runs a second process, which in turn starts ffmpeg
//! and Deno. Killing only the first one leaves the download running, so every run is
//! ended as a group: a Job Object on Windows, a process group on macOS and Linux.

use std::io;
use std::path::Path;
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};

pub struct Spawned {
    pub child: Child,
    pub tree: Arc<Tree>,
}

/// Starts a program without a console window. `stdin_text` is written to its input, then closed.
pub fn spawn(exe: &Path, args: &[String], stdin_text: Option<&str>) -> io::Result<Spawned> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(if stdin_text.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Without these, Python picks the system code page and names in other languages can break.
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    #[cfg(unix)]
    cmd.process_group(0);

    let tree = Tree::new()?;
    let mut child = cmd.spawn()?;
    // yt-dlp needs a moment to unpack before it starts anything, so nothing escapes the group here.
    if let Err(e) = tree.adopt(&child) {
        let _ = child.start_kill();
        return Err(e);
    }
    if let (Some(text), Some(mut stdin)) = (stdin_text, child.stdin.take()) {
        let text = text.to_owned();
        tokio::spawn(async move {
            let _ = stdin.write_all(text.as_bytes()).await;
        });
    }
    Ok(Spawned { child, tree: Arc::new(tree) })
}

/// Runs a program to the end and collects its output. The whole group dies on timeout or drop.
pub async fn capture(
    exe: &Path,
    args: &[String],
    stdin_text: Option<&str>,
    timeout: Duration,
) -> io::Result<Output> {
    let Spawned { child, tree } = spawn(exe, args, stdin_text)?;
    let result = tokio::time::timeout(timeout, child.wait_with_output()).await;
    drop(tree);
    result.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "It took too long to answer."))?
}

/// Calls `on_line` for each line, treating a bare `\r` as a line end because ffmpeg redraws with it.
pub async fn read_lines<R: AsyncRead + Unpin>(mut from: R, mut on_line: impl FnMut(&str)) {
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    while let Ok(n) = from.read(&mut chunk).await {
        if n == 0 {
            break;
        }
        for &byte in &chunk[..n] {
            if byte == b'\n' || byte == b'\r' {
                if !pending.is_empty() {
                    on_line(&String::from_utf8_lossy(&pending));
                    pending.clear();
                }
            } else {
                pending.push(byte);
            }
        }
    }
    if !pending.is_empty() {
        on_line(&String::from_utf8_lossy(&pending));
    }
}

#[cfg(windows)]
mod tree {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// A process and everything it starts. Dropping it, or the app crashing, ends them all.
    pub struct Tree(HANDLE);

    // SAFETY: a job handle may be used from any thread; Windows does the locking.
    unsafe impl Send for Tree {}
    unsafe impl Sync for Tree {}

    impl Tree {
        pub fn new() -> io::Result<Self> {
            // SAFETY: null attributes and name are allowed, and `info` outlives the call.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let tree = Tree(handle);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of_val(&info) as u32,
                );
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(tree)
            }
        }

        pub fn adopt(&self, child: &Child) -> io::Result<()> {
            let Some(process) = child.raw_handle() else { return Ok(()) };
            // SAFETY: both handles are open for the length of the call.
            if unsafe { AssignProcessToJobObject(self.0, process as HANDLE) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn kill(&self) {
            // SAFETY: the handle stays open until drop.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            // SAFETY: created in `new` and closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(unix)]
mod tree {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    /// A process and everything it starts, which share a process group. Dropping it ends them all.
    pub struct Tree(AtomicI32);

    impl Tree {
        pub fn new() -> io::Result<Self> {
            Ok(Tree(AtomicI32::new(0)))
        }
        pub fn adopt(&self, child: &Child) -> io::Result<()> {
            // `spawn` made the child the leader of a new group, so the group has the child's number.
            self.0.store(child.id().map_or(0, |id| id as i32), Ordering::SeqCst);
            Ok(())
        }
        pub fn kill(&self) {
            let group = self.0.swap(0, Ordering::SeqCst);
            if group > 0 {
                // SAFETY: takes no pointers. A group that has already ended is refused without harm.
                unsafe { libc::killpg(group, libc::SIGKILL) };
            }
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            self.kill();
        }
    }
}

pub use tree::Tree;

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stopping_ends_what_the_program_started() {
        let script = ["-c".to_string(), "sleep 30 & echo $!; wait".to_string()];
        let Spawned { mut child, tree } = spawn(Path::new("/bin/sh"), &script, None).unwrap();
        let mut out = child.stdout.take().unwrap();
        let mut line = [0u8; 16];
        let n = out.read(&mut line).await.unwrap();
        let started: i32 = String::from_utf8_lossy(&line[..n]).trim().parse().unwrap();
        // SAFETY: signal 0 only asks whether the process exists.
        let alive = |pid: i32| unsafe { libc::kill(pid, 0) } == 0;
        assert!(alive(started));
        tree.kill();
        child.wait().await.unwrap();
        // The pipe closes once the inner program is gone too, even before the system clears it away.
        let end = tokio::time::timeout(Duration::from_secs(5), out.read(&mut line)).await;
        assert_eq!(end.expect("the inner program kept running").unwrap(), 0);
    }
}
