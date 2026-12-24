//! Finds out what a link is by asking yt-dlp to read it. The address alone can't tell.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::args::{self, Built, JobOptions};
use crate::errors::{self, Fix, Problem};
use crate::maglev::Kind;
use crate::process;
use crate::tools::Tools;

/// Long channels are shown up to here. Downloading all of one is not limited.
const MAX_ENTRIES: usize = 1000;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub kind: Kind,
    /// In bytes, for torrents and files.
    pub size: Option<u64>,
    pub is_playlist: bool,
    pub title: String,
    pub site: String,
    pub url: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub live: bool,
    pub formats: Vec<Format>,
    pub subtitles: Vec<String>,
    pub auto_subtitles: bool,
    pub entries: Vec<Entry>,
    /// How many items there really are, when more exist than are listed.
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Format {
    pub id: String,
    pub ext: String,
    pub height: Option<u64>,
    pub width: Option<u64>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub video: bool,
    pub audio: bool,
    pub size: Option<f64>,
    pub bitrate: Option<f64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub size: Option<u64>,
    pub index: usize,
    pub title: String,
    pub url: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    /// Set for a list inside this list, such as a channel's Videos tab.
    pub count: Option<usize>,
}

pub async fn probe(tools: &Tools, url: &str, options: &JobOptions) -> Result<Preview, Problem> {
    let plain = |message: String| Problem::new(&message, "", Fix::None, "");
    let exe = tools.ytdlp().map_err(|m| Problem::new("yt-dlp isn't installed", "Install it from Settings, under Updates.", Fix::Tools, &m))?;

    let mut built = Built::default();
    args::login(options, &mut built).map_err(plain)?;
    let mut all: Vec<String> = ["--ignore-config", "--encoding", "utf-8", "--color", "never", "--dump-single-json", "--flat-playlist"]
        .map(String::from).to_vec();
    all.extend(["--playlist-items".into(), format!("1:{MAX_ENTRIES}")]);
    all.push(if options.whole_playlist { "--yes-playlist" } else { "--no-playlist" }.into());
    all.extend(tools.location_args());
    all.append(&mut built.args);
    let stdin = built.stdin();
    if stdin.is_some() {
        all.extend(["--config-locations".into(), "-".into()]);
    }
    all.extend(["--".into(), url.into()]);

    let out = process::capture(&exe, &all, stdin.as_deref(), Duration::from_secs(120)).await.map_err(|e| {
        Problem::new("Couldn't read this link", &e.to_string(), Fix::Retry, "")
    })?;
    let info: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    if !info.is_object() {
        return Err(errors::explain(&String::from_utf8_lossy(&out.stderr)));
    }
    Ok(describe(&info, url))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().filter(|s| !s.is_empty()).map(String::from)
}

fn picture(v: &Value) -> Option<String> {
    let web = |s: String| s.starts_with("http").then_some(s);
    text(v, "thumbnail").and_then(web)
        .or_else(|| v["thumbnails"].as_array()?.iter().rev().find_map(|t| text(t, "url").and_then(web)))
}

fn describe(info: &Value, asked: &str) -> Preview {
    let url = text(info, "webpage_url").or_else(|| text(info, "original_url")).unwrap_or_else(|| asked.into());
    let is_playlist = info["_type"] == "playlist";
    let entries: Vec<Entry> = info["entries"].as_array().map_or(vec![], |list| {
        list.iter().enumerate().filter(|(_, e)| e.is_object()).map(|(i, e)| Entry {
            size: None,
            index: i + 1,
            title: text(e, "title").or_else(|| text(e, "id")).unwrap_or_else(|| format!("Item {}", i + 1)),
            url: text(e, "webpage_url").or_else(|| text(e, "url")),
            duration: e["duration"].as_f64(),
            thumbnail: picture(e),
            count: e["entries"].as_array().map(Vec::len),
        }).collect()
    });
    let subtitles = info["subtitles"].as_object().map_or(vec![], |s| {
        s.keys().filter(|k| *k != "live_chat").cloned().collect()
    });
    Preview {
        kind: Kind::Video,
        size: None,
        is_playlist,
        title: text(info, "title").or_else(|| text(info, "id")).unwrap_or_else(|| "Untitled".into()),
        site: text(info, "webpage_url_domain").or_else(|| text(info, "extractor")).unwrap_or_default(),
        uploader: text(info, "uploader").or_else(|| text(info, "channel")),
        duration: info["duration"].as_f64(),
        thumbnail: picture(info),
        live: info["is_live"] == true,
        formats: info["formats"].as_array().map_or(vec![], |f| f.iter().filter_map(format).collect()),
        subtitles,
        auto_subtitles: info["automatic_captions"].as_object().is_some_and(|c| !c.is_empty()),
        total: info["playlist_count"].as_u64().filter(|n| *n > entries.len() as u64),
        entries,
        url,
    }
}

fn format(f: &Value) -> Option<Format> {
    let id = text(f, "format_id")?;
    let codec = |key| text(f, key).filter(|c| c != "none");
    // A missing codec means "unknown", which is not the same as "none".
    let absent = |key: &str| f[key] == "none";
    let (video, audio) = (!absent("vcodec"), !absent("acodec"));
    if !video && !audio {
        return None; // Storyboards and other pictures.
    }
    Some(Format {
        id,
        ext: text(f, "ext").unwrap_or_default(),
        height: f["height"].as_u64(),
        width: f["width"].as_u64(),
        fps: f["fps"].as_f64(),
        video_codec: codec("vcodec"),
        audio_codec: codec("acodec"),
        video,
        audio,
        size: f["filesize"].as_f64().or_else(|| f["filesize_approx"].as_f64()),
        bitrate: f["tbr"].as_f64(),
        note: text(f, "format_note"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn describes_a_video() {
        let p = describe(&json!({
            "title": "A", "webpage_url": "https://v.com/1", "webpage_url_domain": "v.com", "duration": 61.5,
            "thumbnails": [{"url": "https://i/1"}, {"url": "https://i/2"}],
            "subtitles": {"en": [], "live_chat": []}, "automatic_captions": {"th": []},
            "formats": [
                {"format_id": "sb0", "vcodec": "none", "acodec": "none"},
                {"format_id": "137", "vcodec": "avc1", "acodec": "none", "height": 1080, "ext": "mp4", "filesize_approx": 10},
                {"format_id": "0"}
            ]
        }), "x");
        assert!(!p.is_playlist && p.auto_subtitles);
        assert_eq!(p.thumbnail.as_deref(), Some("https://i/2"));
        assert_eq!(p.subtitles, ["en"]);
        assert_eq!(p.formats.len(), 2);
        assert!(p.formats[0].video && !p.formats[0].audio && p.formats[0].size == Some(10.0));
        assert!(p.formats[1].video && p.formats[1].audio);
    }

    #[test]
    fn describes_nested_lists() {
        let p = describe(&json!({
            "_type": "playlist", "title": "Channel", "playlist_count": 9,
            "entries": [{"_type": "playlist", "title": "Videos", "entries": [{}, {}]}, {"id": "b", "url": "https://v/b"}]
        }), "https://v/c");
        assert!(p.is_playlist);
        assert_eq!((p.entries[0].count, p.entries[1].title.as_str(), p.total), (Some(2), "b", Some(9)));
        assert_eq!(p.url, "https://v/c");
    }
}
