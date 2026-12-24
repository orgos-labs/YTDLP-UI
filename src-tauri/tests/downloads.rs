//! Real downloads with the yt-dlp and ffmpeg on this computer, from a server in this file.
//! Run with: cargo test --test downloads -- --include-ignored

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use yt_dlp_ui_lib::args::{AdvancedOption, JobOptions};
use yt_dlp_ui_lib::errors::Fix;
use yt_dlp_ui_lib::maglev::{Kind, Maglev, Sharing, Step};
use yt_dlp_ui_lib::queue::{Job, NewJob, Queue, Status, Update};
use yt_dlp_ui_lib::tools::{Sources, Tool, Tools};
use yt_dlp_ui_lib::{catalog, probe};

/// Paths starting with /slow/ are sent at about 400 KB/s.
fn serve(root: PathBuf) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let root = root.clone();
            std::thread::spawn(move || answer(stream, &root));
        }
    });
    base
}

fn answer(mut stream: TcpStream, root: &Path) -> Option<()> {
    let mut lines = BufReader::new(stream.try_clone().ok()?).lines().map_while(Result::ok);
    let request = lines.next()?;
    let range = lines.take_while(|l| !l.is_empty()).filter_map(|l| {
        let (from, to) = l.to_lowercase().strip_prefix("range: bytes=")?.split_once('-').map(|(a, b)| (a.to_string(), b.to_string()))?;
        Some((from.parse::<usize>().ok()?, to.trim().parse::<usize>().ok()))
    }).last();
    let mut words = request.split(' ');
    let (method, path) = (words.next()?, words.next()?);
    if let Some(tag) = path.strip_suffix("/latest").filter(|_| method == "HEAD") {
        write!(stream, "HTTP/1.1 302 Found\r\nLocation: {tag}/tag/2099.01.02\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok()?;
        return Some(());
    }
    let slow = path.contains("/slow/");
    let name = path.rsplit('/').next()?;
    let Ok(body) = std::fs::read(root.join(name)) else {
        write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok()?;
        return Some(());
    };
    let kind = match name.rsplit('.').next()? {
        "mp4" => "video/mp4",
        "xml" => "application/rss+xml",
        "html" => "text/html",
        _ => "application/octet-stream",
    };
    let (from, to) = range.unwrap_or((0, None));
    let end = to.map_or(body.len(), |t| (t + 1).min(body.len()));
    let from = from.min(end);
    let status = if range.is_some() { "206 Partial Content" } else { "200 OK" };
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n", end - from).ok()?;
    if range.is_some() {
        write!(stream, "Content-Range: bytes {from}-{}/{}\r\n", end - 1, body.len()).ok()?;
    }
    write!(stream, "\r\n").ok()?;
    if method == "HEAD" {
        return Some(());
    }
    for part in body[from..end].chunks(20_000) {
        stream.write_all(part).ok()?;
        if slow {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = stream.read(&mut [0]);
    Some(())
}

/// One small video shared by every test.
static MEDIA: LazyLock<(tempfile::TempDir, String)> = LazyLock::new(|| {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("clip.mp4");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=640x360:d=12", "-f", "lavfi", "-i", "sine=d=12"])
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-b:v", "3M", "-c:a", "aac", "-shortest"])
        .arg(&video).status().unwrap().success();
    assert!(ok, "ffmpeg couldn't make the test video");
    let thai = "%E0%B9%84%E0%B8%97%E0%B8%A2.mp4";
    for name in ["one.mp4", "two.mp4", "three.mp4", thai] {
        std::fs::copy(&video, dir.path().join(name)).unwrap();
    }
    std::fs::write(dir.path().join("data.zip"), numbers(4_000_000)).unwrap();
    std::fs::write(dir.path().join("page.html"), "<html><title>Nothing</title></html>").unwrap();
    let base = serve(dir.path().into());
    let item = |t: &str, f: &str| format!("<item><title>{t}</title><link>{base}/{f}</link><enclosure url=\"{base}/{f}\" type=\"video/mp4\"/></item>");
    let feed = |items: String| format!("<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>รายการ</title>{items}</channel></rss>");
    std::fs::write(dir.path().join("feed.xml"), feed(item("One", "one.mp4") + &item("Two", "two.mp4") + &item("Three", "three.mp4"))).unwrap();
    std::fs::write(dir.path().join("broken.xml"), feed(item("One", "one.mp4") + &item("Gone", "gone.mp4"))).unwrap();
    (dir, base)
});

fn numbers(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

struct Setup {
    queue: Arc<Queue>,
    tools: Arc<Tools>,
    maglev: Arc<Maglev>,
    updates: Arc<std::sync::Mutex<Vec<Job>>>,
    data: tempfile::TempDir,
}

impl Drop for Setup {
    fn drop(&mut self) {
        self.maglev.shutdown();
    }
}

fn setup(max: usize) -> Setup {
    let data = tempfile::tempdir().unwrap();
    let tools = Arc::new(Tools::new(data.path().join("tools"), Sources::default()));
    let updates: Arc<std::sync::Mutex<Vec<Job>>> = Arc::default();
    let seen = updates.clone();
    let maglev = Arc::new(Maglev::new(data.path()));
    let queue = Queue::new(data.path(), tools.clone(), maglev.clone(), max, Box::new(move |u| {
        if let Update::One(job) = u {
            seen.lock().unwrap().push(job.clone());
        }
    }));
    Setup { queue, tools, maglev, updates, data }
}

impl Setup {
    fn out(&self) -> PathBuf {
        self.data.path().join("out")
    }
    fn add(&self, path: &str, change: impl FnOnce(&mut JobOptions)) -> String {
        self.add_kind(Kind::Video, &format!("{}/{path}", MEDIA.1), None, change)
    }
    fn add_kind(&self, kind: Kind, url: &str, files: Option<Vec<u32>>, change: impl FnOnce(&mut JobOptions)) -> String {
        let mut options = JobOptions { folder: self.out().to_string_lossy().into(), ..Default::default() };
        change(&mut options);
        let url = url.to_string();
        self.queue.add(vec![NewJob { kind, files, url: url.clone(), title: url, thumbnail: None, site: "test".into(), options }]).unwrap();
        self.queue.jobs().last().unwrap().id.clone()
    }
    fn job(&self, id: &str) -> Job {
        self.queue.jobs().into_iter().find(|j| j.id == id).unwrap()
    }
    fn wait(&self, id: &str, what: &str, ready: impl Fn(&Job) -> bool) -> Job {
        let start = Instant::now();
        loop {
            let job = self.job(id);
            if ready(&job) {
                return job;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "never {what}: {job:?}\n{}", self.queue.log(id).join("\n"));
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    fn finish(&self, id: &str) -> Job {
        self.wait(id, "finished", |j| !matches!(j.status, Status::Queued | Status::Running))
    }
    fn names(&self) -> Vec<String> {
        fn walk(dir: &Path, found: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.path().is_dir() { walk(&e.path(), found) } else { found.push(e.file_name().to_string_lossy().into()) }
            }
        }
        let mut found = vec![];
        walk(&self.out(), &mut found);
        found.sort();
        found
    }
}

fn running_with(text: &str) -> usize {
    let script = format!("@(Get-CimInstance Win32_Process | Where-Object {{ $_.Name -like 'yt-dlp*' -and $_.CommandLine -like '*{text}*' }}).Count");
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn downloads_a_video_with_live_progress_and_a_thai_name() {
    let s = setup(3);
    let id = s.add("slow/%E0%B9%84%E0%B8%97%E0%B8%A2.mp4", |_| ());
    let job = s.finish(&id);
    assert_eq!(job.status, Status::Done, "{job:?}\n{}", s.queue.log(&id).join("\n"));
    assert!(Path::new(job.file.as_ref().unwrap()).is_file());
    let seen: Vec<f64> = s.updates.lock().unwrap().iter().filter(|j| j.activity.starts_with("Downloading")).filter_map(|j| j.progress.percent).collect();
    assert!(seen.len() > 4 && seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    assert!(seen.iter().any(|p| *p > 10.0 && *p < 90.0));
}

#[test]
#[ignore = "opens local network connections"]
fn maglev_downloads_a_file_and_carries_on_after_stop() {
    let s = setup(3);
    let url = format!("{}/slow/data.zip", MEDIA.1);
    let found = s.maglev.check(&url, Kind::File, &JobOptions::default(), &s.out().to_string_lossy()).unwrap();
    assert_eq!((found.title.as_str(), found.size), ("data.zip", Some(4_000_000)));
    let id = s.add_kind(Kind::File, &url, None, |_| ());
    s.wait(&id, "got going", |j| j.progress.percent.is_some_and(|p| p > 15.0));
    s.queue.stop(std::slice::from_ref(&id));
    let mid = s.job(&id).maglev_id.unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    let Step::Working { progress: held, .. } = s.maglev.step(&mid) else { panic!() };
    std::thread::sleep(Duration::from_millis(500));
    let Step::Working { progress: still, .. } = s.maglev.step(&mid) else { panic!() };
    assert_eq!(held.downloaded, still.downloaded, "kept downloading after Stop");

    s.queue.resume(std::slice::from_ref(&id), None);
    let job = s.finish(&id);
    assert_eq!(job.status, Status::Done, "{job:?}");
    assert!(std::fs::read(job.file.unwrap()).unwrap() == numbers(4_000_000));
    assert_eq!(s.names(), ["data.zip"]);
}

#[test]
#[ignore = "opens local network connections"]
fn maglev_cleans_up_removed_files_and_explains_failures() {
    let s = setup(3);
    let id = s.add_kind(Kind::File, &format!("{}/slow/data.zip", MEDIA.1), None, |_| ());
    s.wait(&id, "got going", |j| j.progress.percent.is_some_and(|p| p > 5.0));
    s.queue.remove(std::slice::from_ref(&id));
    let gone = s.add_kind(Kind::File, &format!("{}/gone.zip", MEDIA.1), None, |_| ());
    let page = s.add_kind(Kind::File, &format!("{}/page.html", MEDIA.1), None, |_| ());
    assert_eq!(s.finish(&gone).problem.unwrap().title, "The file isn't there");
    assert_eq!(s.finish(&page).problem.unwrap().title, "This link opens a web page, not a file");
    std::thread::sleep(Duration::from_millis(800));
    assert!(s.names().is_empty(), "{:?}", s.names());
}

/// A two-file torrent, written by hand: "a.bin" and "b.bin" in a folder called "pair".
fn make_torrent(dir: &Path) -> (PathBuf, PathBuf) {
    use sha1::Digest;
    let (all, piece) = (numbers(3_000_000), 65_536);
    let folder = dir.join("pair");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.bin"), &all[..1_000_000]).unwrap();
    std::fs::write(folder.join("b.bin"), &all[1_000_000..]).unwrap();
    let hashes: Vec<u8> = all.chunks(piece).flat_map(sha1::Sha1::digest).collect();
    let mut t = b"d4:infod5:filesld6:lengthi1000000e4:pathl5:a.bineed6:lengthi2000000e4:pathl5:b.bineee4:name4:pair".to_vec();
    t.extend(format!("12:piece lengthi{piece}e6:pieces{}:", hashes.len()).bytes());
    t.extend(hashes);
    t.extend(b"ee");
    let file = dir.join("pair.torrent");
    std::fs::write(&file, t).unwrap();
    (file, folder)
}

#[test]
#[ignore = "opens local network connections"]
fn maglev_gets_chosen_files_of_a_torrent_from_another_computer() {
    let (sharer, s) = (setup(1), setup(3));
    let (torrent, _) = make_torrent(&sharer.out());
    let link = torrent.to_string_lossy().to_string();
    sharer.maglev.set_sharing(Sharing { after_done: true, ..Default::default() });
    let shared = sharer.add_kind(Kind::Torrent, &link, None, |_| ());
    assert_eq!(sharer.finish(&shared).activity, "Finished, sharing with others");

    let found = s.maglev.check(&link, Kind::Torrent, &JobOptions::default(), &s.out().to_string_lossy()).unwrap();
    assert_eq!(found.title, "pair");
    assert_eq!(found.entries.iter().map(|e| (e.index, e.size)).collect::<Vec<_>>(), [(0, Some(1_000_000)), (1, Some(2_000_000))]);
    let id = s.add_kind(Kind::Torrent, &link, Some(vec![1]), |_| ());
    let job = s.finish(&id);
    assert_eq!((job.status, job.activity.as_str()), (Status::Done, "Finished"), "{job:?}");
    let got = s.out().join("pair").join("b.bin");
    assert!(std::fs::read(got).unwrap() == numbers(3_000_000)[1_000_000..]);
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn makes_an_mp3() {
    let s = setup(3);
    let id = s.add("clip.mp4", |o| o.audio_only = true);
    let job = s.finish(&id);
    assert_eq!(job.status, Status::Done, "{job:?}");
    assert!(job.file.unwrap().ends_with(".mp3"));
    assert!(s.updates.lock().unwrap().iter().any(|j| j.activity == "Converting audio"));
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn cuts_a_clip() {
    let s = setup(3);
    let id = s.add("clip.mp4", |o| { o.clip_start = "0:02".into(); o.clip_end = "0:05".into() });
    let job = s.finish(&id);
    assert_eq!(job.status, Status::Done, "{job:?}\n{}", s.queue.log(&id).join("\n"));
    let out = std::process::Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(job.file.unwrap()).output().unwrap();
    let seconds: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert!((2.0..6.0).contains(&seconds), "{seconds}");
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn stop_ends_every_process_and_resume_continues() {
    let s = setup(3);
    let marker = s.data.path().file_name().unwrap().to_string_lossy().to_string();
    let id = s.add("slow/clip.mp4", |_| ());
    s.wait(&id, "got going", |j| j.progress.percent.is_some_and(|p| p > 20.0));
    assert!(running_with(&marker) >= 2, "yt-dlp normally runs as two processes");
    s.queue.stop(std::slice::from_ref(&id));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(running_with(&marker), 0);
    assert_eq!(s.job(&id).status, Status::Stopped);
    assert!(s.names().iter().any(|n| n.ends_with(".part")), "{:?}", s.names());

    let before = s.updates.lock().unwrap().len();
    s.queue.resume(std::slice::from_ref(&id), None);
    assert_eq!(s.finish(&id).status, Status::Done);
    let first = s.updates.lock().unwrap()[before..].iter().find_map(|j| j.progress.percent).unwrap();
    assert!(first > 15.0, "started over at {first}%");
    assert!(!s.names().iter().any(|n| n.ends_with(".part")));
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn respects_the_limit_and_comes_back_after_a_restart() {
    let s = setup(1);
    let first = s.add("slow/one.mp4", |_| ());
    let second = s.add("slow/two.mp4", |_| ());
    s.wait(&first, "started", |j| j.progress.percent.is_some());
    assert_eq!(s.job(&second).status, Status::Queued);

    let reopened = Queue::new(s.data.path(), s.tools.clone(), s.maglev.clone(), 1, Box::new(|_| ()));
    assert_eq!(reopened.jobs().iter().map(|j| j.status).collect::<Vec<_>>(), [Status::Stopped, Status::Stopped]);

    s.queue.stop(&[first]);
    s.wait(&second, "took the free place", |j| j.status == Status::Running);
    s.queue.remove(&[second]);
    assert_eq!(s.queue.jobs().len(), 1);
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn downloads_chosen_playlist_items() {
    let s = setup(3);
    let id = s.add("feed.xml", |o| { o.is_playlist = true; o.playlist_items = "1,3".into() });
    let job = s.finish(&id);
    assert_eq!((job.status, job.file_count, job.item), (Status::Done, 2, Some((2, 2))), "{}", s.queue.log(&id).join("\n"));
    assert_eq!(s.names(), ["001 - One [one].mp4", "003 - Three [three].mp4"]);
    assert!(job.file.unwrap().contains("รายการ"));
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn reports_failures_and_partly_failed_playlists() {
    let s = setup(3);
    let gone = s.add("gone.mp4", |_| ());
    let page = s.add("page.html", |_| ());
    let list = s.add("broken.xml", |o| o.is_playlist = true);
    let gone = s.finish(&gone);
    assert_eq!((gone.status, gone.problem.unwrap().title.as_str()), (Status::Failed, "This video isn't available"));
    assert_eq!(s.finish(&page).problem.unwrap().title, "No video found at this link");
    let list = s.finish(&list);
    assert_eq!((list.status, list.file_count), (Status::Partial, 1));
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn only_new_skips_what_was_downloaded_before() {
    let s = setup(3);
    let id = s.add("one.mp4", |o| o.only_new = true);
    assert_eq!(s.finish(&id).file_count, 1);
    let again = s.add("one.mp4", |o| o.only_new = true);
    assert_eq!(s.finish(&again).activity, "You already have this");
}

#[test]
#[ignore = "needs yt-dlp and ffmpeg"]
fn passes_advanced_options_and_passwords() {
    let s = setup(3);
    let id = s.add("one.mp4", |o| {
        o.username = "me".into();
        o.password = "it's \"a\" $ecret #1".into();
        o.advanced = vec![
            AdvancedOption { name: "--verbose".into(), values: vec![] },
            AdvancedOption { name: "--write-info-json".into(), values: vec![] },
        ];
    });
    let job = s.finish(&id);
    let log = s.queue.log(&id).join("\n");
    assert_eq!(job.status, Status::Done, "{log}");
    assert!(log.contains("Stdin config: ['--password', 'PRIVATE']"), "{log}");
    assert!(s.names().iter().any(|n| n.ends_with(".info.json")));
    assert!(!std::fs::read_to_string(s.data.path().join("queue.json")).unwrap().contains("ecret"));
}

#[tokio::test]
#[ignore = "needs yt-dlp and ffmpeg"]
async fn detects_videos_playlists_and_dead_links() {
    let s = setup(1);
    let o = JobOptions::default();
    let url = |p: &str| format!("{}/{p}", MEDIA.1);
    let (video, list, page) = (url("clip.mp4"), url("feed.xml"), url("page.html"));
    let (video, list, page) = tokio::join!(
        probe::probe(&s.tools, &video, &o), probe::probe(&s.tools, &list, &o), probe::probe(&s.tools, &page, &o)
    );
    let video = video.unwrap();
    assert!(!video.is_playlist && video.title == "clip" && video.formats.len() == 1);
    let list = list.unwrap();
    assert!(list.is_playlist && list.entries.len() == 3 && list.title == "รายการ");
    assert_eq!(page.unwrap_err().fix, Fix::None);
}

#[tokio::test]
#[ignore = "needs yt-dlp and ffmpeg"]
async fn loads_every_option_and_site_from_the_real_program() {
    let s = setup(1);
    let c = catalog::load(&s.tools.ytdlp().unwrap()).await.unwrap();
    assert!(c.options.len() >= 240 && c.sites.len() > 1500);
    assert!(c.sites.iter().any(|x| x.name == "youtube") && c.sites.iter().any(|x| x.broken));
}

/// Installs real programs from a local copy of the release pages.
#[tokio::test]
#[ignore = "needs yt-dlp and ffmpeg"]
async fn installs_tools_and_rejects_a_bad_checksum() {
    use sha2::Digest;
    let system = setup(1);
    let release = tempfile::tempdir().unwrap();
    let path = |name: &str| release.path().join(name);
    let deno = system.tools.find(Tool::Deno).expect("this test needs Deno on PATH").0;
    std::fs::copy(system.tools.ytdlp().unwrap(), path("yt-dlp.exe")).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path("deno-x86_64-pc-windows-msvc.zip")).unwrap());
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("deno.exe", stored).unwrap();
    std::io::copy(&mut std::fs::File::open(deno).unwrap(), &mut zip).unwrap();
    zip.finish().unwrap();
    let hash = |name: &str| -> String {
        sha2::Sha256::digest(std::fs::read(path(name)).unwrap()).iter().map(|b| format!("{b:02X}")).collect()
    };
    std::fs::write(path("SHA2-256SUMS"), format!("{}  yt-dlp.exe\n", hash("yt-dlp.exe").to_lowercase())).unwrap();
    std::fs::write(path("deno-x86_64-pc-windows-msvc.zip.sha256sum"), format!("\nHash : {}\n", hash("deno-x86_64-pc-windows-msvc.zip"))).unwrap();
    std::fs::write(path("ffmpeg-master-latest-win64-gpl.zip"), "not a zip").unwrap();
    std::fs::write(path("checksums.sha256"), format!("{}  ffmpeg-master-latest-win64-gpl.zip\n", "0".repeat(64))).unwrap();

    let base = format!("{}/releases/latest", serve(release.path().into()));
    let sources = Sources { ytdlp: base.clone(), ytdlp_nightly: base.clone(), ffmpeg: base.clone(), deno: base };
    let home = tempfile::tempdir().unwrap();
    let tools = Tools::new(home.path().join("tools"), sources);
    assert_eq!(tools.latest_ytdlp(false).await.unwrap(), "2099.01.02");

    let seen = std::sync::Mutex::new(vec![]);
    tools.install(Tool::Ytdlp, false, |p| seen.lock().unwrap().push(p.done)).await.unwrap();
    tools.install(Tool::Ytdlp, false, |_| ()).await.unwrap(); // Updating over an existing copy.
    tools.install(Tool::Deno, false, |_| ()).await.unwrap();
    assert!(seen.lock().unwrap().len() > 3);
    let error = tools.install(Tool::Ffmpeg, false, |_| ()).await.unwrap_err();
    assert!(error.contains("checksum"), "{error}");

    let status = tools.status().await;
    assert!(status[0].source == "app" && status[0].version.is_some(), "{status:?}");
    assert!(status[2].source == "app" && status[2].version.is_some(), "{status:?}");
    let mut left: Vec<_> = std::fs::read_dir(home.path().join("tools")).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["deno.exe", "yt-dlp.exe"]);
}
