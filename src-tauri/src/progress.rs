//! Turns yt-dlp's stdout into typed events.
//!
//! yt-dlp is told to print one marked JSON object per update. `|null` matters: without it a
//! missing value prints as a bare `NA`, which is not JSON.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

const DOWNLOAD: &str = "@@DL";
const STEP: &str = "@@PP";
const FILE: &str = "@@FILE";

/// Arguments that make yt-dlp print the lines `parse` understands.
pub fn plumbing_args() -> Vec<String> {
    let download = concat!(
        "download:@@DL{\"id\":%(info.id|null)j,\"title\":%(info.title|null)j,",
        "\"vcodec\":%(info.vcodec|null)j,\"acodec\":%(info.acodec|null)j,",
        "\"done\":%(progress.downloaded_bytes|null)j,\"total\":%(progress.total_bytes|null)j,",
        "\"estimate\":%(progress.total_bytes_estimate|null)j,\"speed\":%(progress.speed|null)j,",
        "\"eta\":%(progress.eta|null)j,\"part\":%(progress.fragment_index|null)j,",
        "\"parts\":%(progress.fragment_count|null)j}"
    );
    let step = "postprocess:@@PP{\"status\":%(progress.status|null)j,\"name\":%(progress.postprocessor|null)j}";
    let file = "after_move:@@FILE{\"path\":%(filepath|null)j,\"title\":%(title|null)j}";
    [
        "--ignore-config", "--newline", "--progress", "--progress-delta", "0.25", "--color", "never",
        "--encoding", "utf-8", "--progress-template", download, "--progress-template", step,
        "--print", file, "--no-quiet",
    ]
    .map(String::from)
    .to_vec()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Progress {
    /// 0 to 100, or nothing when the size is unknown.
    pub percent: Option<f64>,
    pub downloaded: Option<f64>,
    pub total: Option<f64>,
    pub speed: Option<f64>,
    pub eta: Option<f64>,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Download { progress: Progress, title: Option<String>, activity: &'static str },
    /// ffmpeg is cutting a clip and has written this many seconds of it.
    Clip { seconds: f64, bytes: Option<f64> },
    Step(&'static str),
    Item { index: u32, count: u32 },
    File { path: String, title: Option<String> },
    AlreadyHave,
    /// A progress redraw that should not fill up the log.
    Noise,
    Text,
}

#[derive(Deserialize)]
struct RawDownload {
    id: Option<String>,
    title: Option<String>,
    vcodec: Option<String>,
    acodec: Option<String>,
    done: Option<f64>,
    total: Option<f64>,
    estimate: Option<f64>,
    speed: Option<f64>,
    eta: Option<f64>,
    part: Option<f64>,
    parts: Option<f64>,
}

#[derive(Deserialize)]
struct RawStep {
    status: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct RawFile {
    path: Option<String>,
    title: Option<String>,
}

static ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[download\] Downloading item (\d+) of (\d+)").unwrap());
static FFMPEG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:frame=.*?)?\s*L?size=\s*(?:(\d+)\s*(?:kB|KiB)|N/A).*time=(-?)(?:N/A|(\d+):(\d+):([\d.]+))").unwrap());

pub fn parse(line: &str) -> Event {
    if let Some(json) = line.strip_prefix(DOWNLOAD) {
        return serde_json::from_str(json).map(download_event).unwrap_or(Event::Noise);
    }
    if let Some(json) = line.strip_prefix(STEP) {
        return match serde_json::from_str::<RawStep>(json) {
            Ok(RawStep { status: Some(s), name: Some(n) }) if s == "started" => Event::Step(step_name(&n)),
            _ => Event::Noise,
        };
    }
    if let Some(json) = line.strip_prefix(FILE) {
        return match serde_json::from_str::<RawFile>(json) {
            Ok(RawFile { path: Some(path), title }) => Event::File { path, title },
            _ => Event::Noise,
        };
    }
    if let Some(m) = ITEM.captures(line) {
        if let (Ok(index), Ok(count)) = (m[1].parse(), m[2].parse()) {
            return Event::Item { index, count };
        }
    }
    if let Some(m) = FFMPEG.captures(line) {
        // Reading ffmpeg's clock for clip progress follows imsyy/yt-dlp-gui (MIT).
        let number = |i: usize| m.get(i).and_then(|n| n.as_str().parse::<f64>().ok());
        let seconds = match (number(3), number(4), number(5)) {
            (Some(h), Some(min), Some(s)) if m[2].is_empty() => h * 3600.0 + min * 60.0 + s,
            _ => 0.0,
        };
        return Event::Clip { seconds, bytes: number(1).map(|k| k * 1024.0) };
    }
    if line.contains("has already been recorded in the archive") {
        return Event::AlreadyHave;
    }
    Event::Text
}

fn download_event(raw: RawDownload) -> Event {
    let total = raw.total.or(raw.estimate).filter(|t| *t > 0.0);
    let by_size = raw.done.zip(total).map(|(done, total)| done / total);
    let by_part = raw.part.zip(raw.parts).filter(|(_, parts)| *parts > 0.0).map(|(p, all)| p / all);
    // Size estimates for streamed parts jump around, so the part count wins when there is one.
    let ratio = if raw.total.is_none() { by_part.or(by_size) } else { by_size };
    let none = |codec: &Option<String>| codec.as_deref() == Some("none");
    let activity = if raw.id.is_none() {
        "Downloading extras"
    } else if none(&raw.vcodec) {
        "Downloading audio"
    } else if none(&raw.acodec) {
        "Downloading video"
    } else {
        "Downloading"
    };
    Event::Download {
        progress: Progress {
            percent: ratio.map(|r| (r * 100.0).clamp(0.0, 100.0)),
            downloaded: raw.done,
            total,
            speed: raw.speed,
            eta: raw.eta,
        },
        title: raw.title,
        activity,
    }
}

fn step_name(name: &str) -> &'static str {
    match name {
        "Merger" => "Joining video and audio",
        "ExtractAudio" => "Converting audio",
        "VideoRemuxer" => "Changing the file type",
        "VideoConvertor" => "Converting video",
        "EmbedSubtitle" => "Adding subtitles",
        "SubtitlesConvertor" => "Converting subtitles",
        "EmbedThumbnail" => "Adding the cover image",
        "ThumbnailsConvertor" => "Converting the cover image",
        "Metadata" => "Adding title and artist",
        "SponsorBlock" => "Looking up sponsor segments",
        "ModifyChapters" => "Cutting segments",
        "SplitChapters" => "Splitting chapters",
        "Concat" => "Joining the playlist",
        "MoveFiles" => "Saving",
        "Exec" => "Running your command",
        n if n.starts_with("Fixup") => "Repairing the file",
        _ => "Finishing",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_normal_update() {
        let line = r#"@@DL{"id":"a","title":"\u0e44\u0e17\u0e22","vcodec":"h264","acodec":"none","done":50,"total":200,"estimate":null,"speed":10.5,"eta":3,"part":null,"parts":null}"#;
        let Event::Download { progress, title, activity } = parse(line) else { panic!() };
        assert_eq!(progress.percent, Some(25.0));
        assert_eq!(title.as_deref(), Some("ไทย"));
        assert_eq!(activity, "Downloading video");
    }

    #[test]
    fn uses_part_counts_when_the_size_is_a_guess() {
        let line = r#"@@DL{"id":"a","title":null,"vcodec":null,"acodec":null,"done":9,"total":null,"estimate":10,"speed":null,"eta":null,"part":1,"parts":4}"#;
        let Event::Download { progress, .. } = parse(line) else { panic!() };
        assert_eq!(progress.percent, Some(25.0));
    }

    #[test]
    fn unknown_size_has_no_percent() {
        let line = r#"@@DL{"id":"a","title":null,"vcodec":null,"acodec":null,"done":9,"total":null,"estimate":null,"speed":null,"eta":null,"part":null,"parts":null}"#;
        let Event::Download { progress, .. } = parse(line) else { panic!() };
        assert_eq!(progress.percent, None);
        assert_eq!(progress.downloaded, Some(9.0));
    }

    #[test]
    fn reads_steps_items_and_files() {
        assert_eq!(parse(r#"@@PP{"status":"started","name":"Merger"}"#), Event::Step("Joining video and audio"));
        assert_eq!(parse(r#"@@PP{"status":"finished","name":"Merger"}"#), Event::Noise);
        assert_eq!(parse("[download] Downloading item 2 of 5"), Event::Item { index: 2, count: 5 });
        assert_eq!(
            parse(r#"@@FILE{"path":"C:\\a b.mp4","title":"a"}"#),
            Event::File { path: r"C:\a b.mp4".into(), title: Some("a".into()) }
        );
    }

    #[test]
    fn reads_ffmpeg_and_ignores_broken_lines() {
        let line = "frame=  100 fps= 25 q=-1.0 size=    2048KiB time=00:00:04.00 bitrate=4194.3kbits/s speed=1x";
        assert_eq!(parse(line), Event::Clip { seconds: 4.0, bytes: Some(2048.0 * 1024.0) });
        let early = "frame=    0 fps=0.0 q=0.0 size=       0kB time=-577014:32:22.77 bitrate=N/A speed=N/A";
        assert_eq!(parse(early), Event::Clip { seconds: 0.0, bytes: Some(0.0) });
        assert_eq!(parse("@@DL{broken"), Event::Noise);
        assert_eq!(parse("[info] hello"), Event::Text);
    }
}
