//! Says what went wrong in plain words and what to do about it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fix {
    Login,
    Update,
    Tools,
    Quality,
    Retry,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub title: String,
    pub help: String,
    pub fix: Fix,
    /// yt-dlp's own words.
    pub detail: String,
}

impl Problem {
    pub fn new(title: &str, help: &str, fix: Fix, detail: &str) -> Self {
        Problem { title: title.into(), help: help.into(), fix, detail: detail.into() }
    }
}

/// Every phrase in a rule is lower case. The first rule with a match wins, so specific ones go first.
const RULES: &[(&[&str], &str, &str, Fix)] = &[
    (&["dpapi", "could not copy chrome cookie database", "could not find chrome cookies", "cookies database"],
     "Your browser won't share its login",
     "Chrome and Edge often block this on Windows. Sign in with Firefox and choose it instead, or use a cookies file.", Fix::Login),
    (&["drm"], "This video is copy-protected",
     "It uses DRM, which yt-dlp doesn't support. It can't be downloaded.", Fix::None),
    (&["not a bot"], "The site wants to check you're human",
     "Choose the browser where you're signed in, then try again. Waiting a while can also help.", Fix::Login),
    (&["confirm your age", "age-restricted", "age restricted"], "This video is age-restricted",
     "Choose the browser where you're signed in, then try again.", Fix::Login),
    (&["join this channel", "members-only", "members only"], "This video is for members",
     "Choose the browser where your member account is signed in, then try again.", Fix::Login),
    (&["private video", "video is private", "is private"], "This video is private",
     "If your account can see it, choose the browser where you're signed in.", Fix::Login),
    (&["not available in your country", "geo restrict", "geo-restrict", "not available from your location", "blocked it in your country"],
     "This video isn't available in your country",
     "The site limits where it can be watched. A proxy in a country where it's allowed may work.", Fix::None),
    (&["http error 429", "too many requests", "try again later", "rate-limit", "rate limit"],
     "The site is asking you to slow down",
     "Too many requests came from your connection. Wait an hour or so before trying again.", Fix::Retry),
    (&["premieres in", "live event will begin", "this live event", "is upcoming"], "This hasn't started yet",
     "Try again once the video or stream is live.", Fix::Retry),
    (&["--username", "--cookies", "login required", "log in", "logged in", "login is needed", "registered users", "sign in"],
     "This needs you to sign in",
     "Choose the browser where you're signed in, then try again.", Fix::Login),
    (&["requested format is not available"], "That quality isn't available",
     "Pick a different quality or file type.", Fix::Quality),
    (&["ffmpeg is not installed", "ffmpeg not found", "ffprobe and ffmpeg not found", "ffprobe not found"],
     "ffmpeg is missing", "Install it from Settings, under Updates, then try again.", Fix::Tools),
    (&["no space left", "not enough space", "errno 28"], "Your disk is full",
     "Free up some space or choose another folder.", Fix::Retry),
    (&["permission denied", "access is denied", "errno 13"], "The file couldn't be saved",
     "Another program may have it open, or the folder may be protected. Try another folder.", Fix::Retry),
    (&["unsupported url"], NO_VIDEO,
     "Open the page of the video itself and copy that link. The site may also not be supported.", Fix::None),
    (&["http error 404", "video unavailable", "is unavailable", "has been removed", "no longer available", "does not exist", "not available"],
     "This video isn't available", "It may have been removed, or the link may be wrong.", Fix::None),
    (&["http error 403", "forbidden", "cloudflare"], "The site refused the download",
     "Update yt-dlp first. If that doesn't help, choose the browser where you're signed in.", Fix::Update),
    (&["getaddrinfo", "unable to connect", "connection refused", "failed to establish", "timed out", "network is unreachable", "connection reset", "name resolution"],
     "Couldn't reach the site", "Check your internet connection and try again.", Fix::Retry),
    (&["is not a valid url"], "That doesn't look like a link", "Copy the full address, starting with https://.", Fix::None),
    (&["unable to extract", "no video formats found", "unable to download", "please report this issue"],
     "The site has probably changed", "Update yt-dlp, which gets fixes often, then try again.", Fix::Update),
];

/// The title of the rule for pages yt-dlp finds nothing on.
pub const NO_VIDEO: &str = "No video found at this link";

pub fn explain(stderr: &str) -> Problem {
    let errors: Vec<&str> = stderr.lines().filter(|l| l.contains("ERROR:") || l.contains("error:")).collect();
    let detail = match errors.last() {
        Some(line) => line.trim_start_matches("ERROR:").trim(),
        None => stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim(),
    };
    let text = detail.to_lowercase();
    for (phrases, title, help, fix) in RULES {
        if phrases.iter().any(|p| text.contains(p)) {
            return Problem::new(title, help, *fix, detail);
        }
    }
    Problem::new("The download didn't work", "The details below may say why. Updating yt-dlp often helps.", Fix::Update, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix_for(text: &str) -> (String, Fix) {
        let p = explain(text);
        (p.title, p.fix)
    }

    #[test]
    fn recognises_real_messages() {
        let cases = [
            ("ERROR: [youtube] x: Sign in to confirm you\u{2019}re not a bot. Use --cookies-from-browser", "The site wants to check you're human"),
            ("ERROR: [youtube] x: Private video. Sign in if you've been granted access", "This video is private"),
            ("ERROR: [youtube] x: This video is unavailable", "This video isn't available"),
            ("ERROR: Unsupported URL: http://127.0.0.1/", "No video found at this link"),
            ("ERROR: Failed to decrypt with DPAPI. See https://", "Your browser won't share its login"),
            ("ERROR: [x] y: This video is DRM protected", "This video is copy-protected"),
            ("ERROR: unable to download video data: HTTP Error 403: Forbidden", "The site refused the download"),
            ("ERROR: [x] Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>", "Couldn't reach the site"),
            ("ERROR: [y] z: Requested format is not available. Use --list-formats", "That quality isn't available"),
        ];
        for (text, title) in cases {
            assert_eq!(fix_for(text).0, title, "{text}");
        }
    }

    #[test]
    fn keeps_the_original_words_and_ignores_warnings() {
        let p = explain("WARNING: Private video nearby\nERROR: something odd\n");
        assert_eq!(p.detail, "something odd");
        assert_eq!(p.title, "The download didn't work");
    }
}
