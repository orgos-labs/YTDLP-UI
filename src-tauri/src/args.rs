//! Turns the choices in the window into yt-dlp arguments. No shell is ever involved.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize, Serializer};

use crate::catalog;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedOption {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PickedFormat {
    pub id: String,
    pub video: bool,
    pub audio: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JobOptions {
    pub quality: String,
    pub format: Option<PickedFormat>,
    pub container: String,
    /// "h264", "vp9", "av01", or empty for the best one.
    pub codec: String,
    pub audio_only: bool,
    pub audio_format: String,
    pub subtitles: bool,
    pub subtitle_langs: String,
    pub auto_subtitles: bool,
    pub thumbnail: bool,
    pub metadata: bool,
    pub sponsorblock: String,
    pub clip_start: String,
    pub clip_end: String,
    pub browser: String,
    pub cookies_file: String,
    pub username: String,
    /// Kept in memory only: never written to disk or sent back to the window.
    #[serde(skip_serializing)]
    pub password: String,
    pub rate_limit: String,
    pub only_new: bool,
    pub whole_playlist: bool,
    pub playlist_items: String,
    pub is_playlist: bool,
    pub folder: String,
    pub filename: String,
    #[serde(serialize_with = "without_secrets")]
    pub advanced: Vec<AdvancedOption>,
}

impl Default for JobOptions {
    fn default() -> Self {
        JobOptions {
            quality: "best".into(),
            format: None,
            container: "auto".into(),
            codec: String::new(),
            audio_only: false,
            audio_format: "mp3".into(),
            subtitles: false,
            subtitle_langs: "en.*".into(),
            auto_subtitles: false,
            thumbnail: false,
            metadata: true,
            sponsorblock: "off".into(),
            clip_start: String::new(),
            clip_end: String::new(),
            browser: String::new(),
            cookies_file: String::new(),
            username: String::new(),
            password: String::new(),
            rate_limit: String::new(),
            only_new: false,
            whole_playlist: false,
            playlist_items: String::new(),
            is_playlist: false,
            folder: String::new(),
            filename: String::new(),
            advanced: vec![],
        }
    }
}

fn without_secrets<S: Serializer>(options: &[AdvancedOption], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(options.iter().map(|o| {
        let hide = catalog::is_secret(&o.name);
        AdvancedOption { name: o.name.clone(), values: if hide { vec![] } else { o.values.clone() } }
    }))
}

#[derive(Debug, Default, PartialEq)]
pub struct Built {
    pub args: Vec<String>,
    /// Extra options passed through stdin, so passwords don't show up in the process list.
    pub secrets: Vec<(String, String)>,
}

impl Built {
    fn push<const N: usize>(&mut self, args: [&str; N]) {
        self.args.extend(args.map(String::from));
    }

    /// yt-dlp reads this as a config file, which follows shell quoting rules.
    pub fn stdin(&self) -> Option<String> {
        (!self.secrets.is_empty()).then(|| {
            self.secrets.iter().map(|(name, value)| format!("{name} '{}'\n", value.replace('\'', r#"'"'"'"#))).collect()
        })
    }
}

static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+:){0,2}\d+(\.\d+)?$").unwrap());
static RATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+(\.\d+)?[KMGkmg]?$").unwrap());
static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^--[a-zA-Z0-9][a-zA-Z0-9-]*$").unwrap());
static ITEMS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\d:,\-]+$").unwrap());

const SINGLE_NAME: &str = "%(title).180B [%(id)s].%(ext)s";
const PLAYLIST_NAME: &str =
    "%(playlist_title,playlist_id|Playlist).80B/%(playlist_index)03d - %(title).150B [%(id)s].%(ext)s";

/// Login options. Also used when reading a link, before anything is downloaded.
pub fn login(o: &JobOptions, built: &mut Built) -> Result<(), String> {
    if !o.browser.is_empty() {
        built.push(["--cookies-from-browser", &o.browser]);
    }
    if !o.cookies_file.is_empty() {
        built.push(["--cookies", &o.cookies_file]);
    }
    if !o.username.is_empty() {
        built.push(["--username", &o.username]);
        if o.password.is_empty() {
            return Err("Type your password again. It isn't saved between sessions.".into());
        }
        built.secrets.push(("--password".into(), o.password.clone()));
    }
    if built.secrets.iter().any(|(_, v)| v.contains(['\n', '\r'])) {
        return Err("Passwords can't contain a line break.".into());
    }
    Ok(())
}

pub fn build(o: &JobOptions, archive: &str) -> Result<Built, String> {
    let mut b = Built::default();
    if o.audio_only {
        audio(o, &mut b)?;
    } else {
        video(o, &mut b)?;
    }

    if o.subtitles {
        b.push(["--write-subs"]);
        if o.auto_subtitles {
            b.push(["--write-auto-subs"]);
        }
        let langs = o.subtitle_langs.trim();
        b.push(["--sub-langs", if langs.is_empty() { "en.*" } else { langs }]);
        if !o.audio_only {
            b.push(["--embed-subs"]);
        }
    }
    if o.thumbnail && !(o.audio_only && o.audio_format == "wav") {
        b.push(["--embed-thumbnail"]);
        if !o.audio_only && matches!(o.container.as_str(), "auto" | "webm") && o.quality != "compat" {
            // WebM can't hold a cover image.
            b.push(["--remux-video", "webm>mkv"]);
        }
    }
    if o.metadata {
        b.push(["--embed-metadata"]);
    }
    match o.sponsorblock.as_str() {
        "mark" => b.push(["--sponsorblock-mark", "all"]),
        "remove" => b.push(["--sponsorblock-remove", "default"]),
        _ => {}
    }

    let (start, end) = (o.clip_start.trim(), o.clip_end.trim());
    if !start.is_empty() || !end.is_empty() {
        for time in [start, end] {
            if !time.is_empty() && !TIME.is_match(time) {
                return Err(format!("\"{time}\" isn't a time. Use something like 1:30 or 90."));
            }
        }
        let start = if start.is_empty() { "0" } else { start };
        let end = if end.is_empty() { "inf" } else { end };
        if !o.clip_end.trim().is_empty() && clip_length(o).is_none() {
            return Err("The end of the part has to come after its start.".into());
        }
        b.push(["--download-sections", &format!("*{start}-{end}")]);
    }

    login(o, &mut b)?;

    let rate = o.rate_limit.trim();
    if !rate.is_empty() {
        if !RATE.is_match(rate) {
            return Err(format!("\"{rate}\" isn't a speed. Use something like 500K or 2M."));
        }
        b.push(["--limit-rate", rate]);
    }
    if !o.advanced.iter().any(|a| a.name == "--concurrent-fragments") {
        // Streamed videos come in small parts. yt-dlp fetches one at a time unless told otherwise.
        b.push(["--concurrent-fragments", "4"]);
    }
    if o.only_new {
        b.push(["--download-archive", archive]);
    }

    b.push([if o.whole_playlist { "--yes-playlist" } else { "--no-playlist" }]);
    if !o.playlist_items.is_empty() {
        if !ITEMS.is_match(&o.playlist_items) {
            return Err("The playlist selection isn't valid. Use something like 1:3,7.".into());
        }
        b.push(["--playlist-items", &o.playlist_items]);
    }

    if !o.folder.is_empty() {
        b.push(["--paths", &format!("home:{}", o.folder)]);
    }
    let name = o.filename.trim();
    let default_name = if o.is_playlist { PLAYLIST_NAME } else { SINGLE_NAME };
    b.push(["--output", if name.is_empty() { default_name } else { name }]);

    advanced(&o.advanced, &mut b)?;
    Ok(b)
}

fn video(o: &JobOptions, b: &mut Built) -> Result<(), String> {
    if let Some(f) = &o.format {
        let id = &f.id;
        let selector = if f.video && !f.audio { format!("{id}+ba/{id}") } else { id.clone() };
        b.push(["--format", &selector]);
    }
    let codec = match o.codec.as_str() {
        "" if o.container == "mp4" => ",vcodec:h264,acodec:aac".into(),
        "" => String::new(),
        c @ ("h264" | "vp9" | "av01") => format!(",vcodec:{c}"),
        other => return Err(format!("Unknown video format \"{other}\".")),
    };
    let sort = match o.quality.as_str() {
        "best" if codec.is_empty() => None,
        // A named codec only decides between versions of the same sharpness. MP4 on its own puts playing everywhere first.
        "best" if o.codec.is_empty() => Some(codec[1..].to_string()),
        "best" => Some(format!("res,fps{codec}")),
        "smallest" => Some("+size,+br,+res,+fps".to_string()),
        "compat" => {
            b.push(["--preset-alias", "mp4"]);
            return Ok(());
        }
        height if height.parse::<u32>().is_ok() => {
            Some(format!("res:{height}{codec}"))
        }
        other => return Err(format!("Unknown quality \"{other}\".")),
    };
    if let (Some(sort), None) = (sort, &o.format) {
        b.push(["--format-sort", &sort]);
    }
    match o.container.as_str() {
        "auto" => {}
        c @ ("mp4" | "mkv") => b.push(["--merge-output-format", c, "--remux-video", c]),
        "webm" => b.push(["--prefer-free-formats", "--merge-output-format", "webm/mkv"]),
        other => return Err(format!("Unknown file type \"{other}\".")),
    }
    Ok(())
}

fn audio(o: &JobOptions, b: &mut Built) -> Result<(), String> {
    let format = o.audio_format.as_str();
    // Taking a stream that is already in the right codec avoids converting it twice.
    let selector = match format {
        "best" | "flac" | "wav" => "ba/b",
        "mp3" => "ba[acodec^=mp3]/ba/b",
        "m4a" => "ba[acodec^=mp4a]/ba[acodec^=aac]/ba/b",
        "opus" => "ba[acodec^=opus]/ba/b",
        other => return Err(format!("Unknown audio type \"{other}\".")),
    };
    match &o.format {
        Some(f) if f.audio => b.push(["--format", &f.id]),
        _ => b.push(["--format", selector]),
    }
    b.push(["--extract-audio", "--audio-format", format, "--audio-quality", "0"]);
    Ok(())
}

fn advanced(options: &[AdvancedOption], b: &mut Built) -> Result<(), String> {
    for o in options {
        if !NAME.is_match(&o.name) {
            return Err(format!("\"{}\" isn't an option name.", o.name));
        }
        if catalog::is_managed(&o.name) || catalog::is_lookup(&o.name) {
            return Err(format!("{} can't be used for a download.", o.name));
        }
        if catalog::is_secret(&o.name) {
            match o.values.first().filter(|v| !v.is_empty()) {
                Some(v) if v.contains(['\n', '\r']) => return Err("Passwords can't contain a line break.".into()),
                Some(v) => b.secrets.push((o.name.clone(), v.clone())),
                None => return Err(format!("Type the value for {} again. It isn't saved.", o.name)),
            }
            continue;
        }
        match o.values.as_slice() {
            [] => b.args.push(o.name.clone()),
            // The = form keeps values that start with a dash from being read as options.
            [first, rest @ ..] => {
                b.args.push(format!("{}={first}", o.name));
                b.args.extend(rest.iter().cloned());
            }
        }
    }
    Ok(())
}

/// How long the chosen part is, in seconds, when both ends are known.
pub fn clip_length(o: &JobOptions) -> Option<f64> {
    let seconds = |t: &str| t.trim().split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?));
    let start = if o.clip_start.trim().is_empty() { 0.0 } else { seconds(&o.clip_start)? };
    Some(seconds(&o.clip_end)? - start).filter(|length| *length > 0.0)
}

/// The command as you could paste it into PowerShell, with secrets hidden.
pub fn preview(built: &Built, url: &str) -> String {
    let hidden = built.secrets.iter().flat_map(|(name, _)| [name.clone(), "••••".into()]);
    let url = if url.is_empty() { "<link>" } else { url };
    std::iter::once("yt-dlp".to_string())
        .chain(built.args.iter().cloned())
        .chain(hidden)
        .chain(["--".into(), url.into()])
        .map(|arg| quote(&arg))
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:\\=+•".contains(c))
        && arg != "--";
    if plain { arg.into() } else { format!("'{}'", arg.replace('\'', "''")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(change: impl FnOnce(&mut JobOptions)) -> String {
        let mut o = JobOptions { metadata: false, ..Default::default() };
        change(&mut o);
        build(&o, "archive.txt").unwrap().args.join(" ")
    }
    fn error(change: impl FnOnce(&mut JobOptions)) -> String {
        let mut o = JobOptions::default();
        change(&mut o);
        build(&o, "").unwrap_err()
    }

    #[test]
    fn presets() {
        assert!(!args(|_| ()).contains("--format"));
        assert!(args(|o| o.quality = "720".into()).contains("--format-sort res:720"));
        assert!(args(|o| o.quality = "smallest".into()).contains("--format-sort +size,+br,+res,+fps"));
        assert!(args(|o| o.quality = "compat".into()).contains("--preset-alias mp4"));
        let mp4 = args(|o| { o.quality = "1080".into(); o.container = "mp4".into() });
        assert!(mp4.contains("res:1080,vcodec:h264,acodec:aac") && mp4.contains("--remux-video mp4"));
    }

    #[test]
    fn audio_only_ignores_video_choices() {
        let a = args(|o| { o.audio_only = true; o.quality = "720".into(); o.audio_format = "opus".into() });
        assert!(a.contains("--extract-audio --audio-format opus --audio-quality 0"));
        assert!(!a.contains("res:720"));
        assert!(!args(|o| { o.audio_only = true; o.audio_format = "wav".into(); o.thumbnail = true }).contains("thumbnail"));
    }

    #[test]
    fn picked_format_gets_sound_when_it_has_none() {
        let pick = |audio| Some(PickedFormat { id: "137".into(), video: true, audio });
        assert!(args(|o| o.format = pick(false)).contains("--format 137+ba/137"));
        assert!(args(|o| o.format = pick(true)).contains("--format 137 "));
    }

    #[test]
    fn codec_choice_never_costs_sharpness() {
        assert!(args(|o| o.codec = "av01".into()).contains("--format-sort res,fps,vcodec:av01"));
        assert!(args(|o| { o.codec = "h264".into(); o.quality = "1080".into() }).contains("--format-sort res:1080,vcodec:h264"));
    }

    #[test]
    fn your_own_number_of_parts_wins() {
        assert!(args(|_| ()).contains("--concurrent-fragments 4"));
        let own = args(|o| o.advanced = vec![AdvancedOption { name: "--concurrent-fragments".into(), values: vec!["8".into()] }]);
        assert!(own.contains("--concurrent-fragments=8") && !own.contains("fragments 4"));
    }

    #[test]
    fn measures_clips() {
        let length = |a: &str, b: &str| clip_length(&JobOptions { clip_start: a.into(), clip_end: b.into(), ..Default::default() });
        assert_eq!(length("1:30", "2:00"), Some(30.0));
        assert_eq!(length("", "1:00:00"), Some(3600.0));
        assert_eq!(length("5", ""), None);
        assert!(error(|o| { o.clip_start = "2:00".into(); o.clip_end = "1:00".into() }).contains("after its start"));
    }

    #[test]
    fn clips() {
        assert!(args(|o| o.clip_start = "1:30".into()).contains("--download-sections *1:30-inf"));
        assert!(args(|o| o.clip_end = "90".into()).contains("--download-sections *0-90"));
        assert!(error(|o| o.clip_start = "soon".into()).contains("isn't a time"));
    }

    #[test]
    fn passwords_stay_off_the_command_line_and_disk() {
        let mut o = JobOptions { username: "me".into(), password: "it's $ecret".into(), ..Default::default() };
        o.advanced.push(AdvancedOption { name: "--video-password".into(), values: vec!["hunter2".into()] });
        let b = build(&o, "").unwrap();
        assert!(!b.args.join(" ").contains("ecret") && !b.args.join(" ").contains("hunter2"));
        assert_eq!(b.stdin().unwrap(), "--password 'it'\"'\"'s $ecret'\n--video-password 'hunter2'\n");
        let shown = preview(&b, "https://x.y");
        assert!(!shown.contains("ecret") && !shown.contains("hunter2") && shown.contains("••••"));
        let saved = serde_json::to_string(&o).unwrap();
        assert!(!saved.contains("ecret") && !saved.contains("hunter2"));
    }

    #[test]
    fn advanced_options() {
        let add = |name: &str, values: &[&str]| AdvancedOption {
            name: name.into(), values: values.iter().map(|v| v.to_string()).collect(),
        };
        let a = args(|o| o.advanced = vec![add("--no-mtime", &[]), add("--retries", &["-1"]), add("--print-to-file", &["%(id)s", "a b.txt"])]);
        assert!(a.ends_with("--no-mtime --retries=-1 --print-to-file=%(id)s a b.txt"));
        assert!(error(|o| o.advanced = vec![add("--newline", &[])]).contains("can't be used"));
        assert!(error(|o| o.advanced = vec![add("x; calc", &[])]).contains("isn't an option"));
    }

    #[test]
    fn preview_is_quoted_for_powershell() {
        let b = Built { args: vec!["--output".into(), "it's %(title)s".into()], secrets: vec![] };
        assert_eq!(preview(&b, "https://a.b/?x=1&y=2"), "yt-dlp --output 'it''s %(title)s' '--' 'https://a.b/?x=1&y=2'");
    }
}
