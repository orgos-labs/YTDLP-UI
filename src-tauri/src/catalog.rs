//! Reads every option and site from yt-dlp itself, so new ones show up after an update.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::Serialize;

use crate::process;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Changes how a download works.
    Setting,
    /// Prints information and downloads nothing. Has a Run button.
    Lookup,
    /// The app sets this itself.
    Managed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionDef {
    pub name: String,
    pub short: Option<String>,
    pub section: String,
    /// One entry per value the option takes. Empty for a plain switch.
    pub values: Vec<String>,
    pub help: String,
    /// Known answers, offered as suggestions.
    pub choices: Vec<String>,
    /// The option that undoes this one, if yt-dlp has it.
    pub opposite: Option<String>,
    pub repeatable: bool,
    pub kind: Kind,
    pub note: Option<&'static str>,
    pub warning: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Site {
    pub name: String,
    pub broken: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Catalog {
    pub options: Vec<OptionDef>,
    pub sites: Vec<Site>,
}

const MANAGED: &[(&str, &str)] = &[
    ("--help", "This page is the help."),
    ("--version", "Shown in Settings, under Updates."),
    ("--update", "Update it in Settings, under Updates."),
    ("--no-update", "Update it in Settings, under Updates."),
    ("--update-to", "Update it in Settings, under Updates."),
    ("--ignore-config", "The app keeps its own settings, so outside config files are not read."),
    ("--config-locations", "The app uses this to pass passwords privately."),
    ("--no-config-locations", "The app uses config input to pass passwords privately."),
    ("--ffmpeg-location", "Set from Settings, under Updates."),
    ("--batch-file", "Paste several links on the Download page instead."),
    ("--no-batch-file", "Paste several links on the Download page instead."),
    ("--quiet", "The app reads yt-dlp's messages to show progress."),
    ("--no-quiet", "The app reads yt-dlp's messages to show progress."),
    ("--newline", "Needed for live progress."),
    ("--progress", "Needed for live progress."),
    ("--no-progress", "Needed for live progress."),
    ("--progress-template", "Needed for live progress."),
    ("--progress-delta", "Needed for live progress."),
    ("--console-title", "There is no console window."),
    ("--color", "Colour codes would break live progress."),
    ("--encoding", "Always UTF-8, so every language displays correctly."),
];

const LOOKUPS: &[&str] = &[
    "--list-extractors", "--extractor-descriptions", "--list-impersonate-targets", "--ap-list-mso",
    "--list-formats", "--list-subs", "--list-thumbnails", "--dump-json", "--dump-single-json",
    "--rm-cache-dir",
];
/// Lookups that work without a link.
const LOOKUPS_WITHOUT_URL: &[&str] = &[
    "--list-extractors", "--extractor-descriptions", "--list-impersonate-targets", "--ap-list-mso",
    "--rm-cache-dir",
];

const WARNINGS: &[(&str, &str)] = &[
    ("--exec", "Runs a command on your computer after each download. Only use commands you understand."),
    ("--netrc-cmd", "Runs a command on your computer. Only use commands you understand."),
    ("--alias", "Can hide other options, including ones that run commands."),
    ("--downloader", "Runs another program on your computer."),
    ("--downloader-args", "Passed directly to another program."),
    ("--postprocessor-args", "Passed directly to ffmpeg. Wrong values can break downloads."),
    ("--plugin-dirs", "Plugins are programs. Only load ones you trust."),
    ("--use-postprocessor", "Can run plugin code. Only use ones you trust."),
    ("--remote-components", "Lets yt-dlp download and run extra code."),
    ("--enable-file-urls", "Lets links read files on your computer."),
    ("--no-check-certificates", "Turns off the check that you're talking to the real site."),
    ("--prefer-insecure", "Sends requests without encryption."),
    ("--legacy-server-connect", "Allows older, less secure connections."),
    ("--force-overwrites", "Replaces files you already have."),
    ("--print-traffic", "The log will contain cookies and login details."),
    ("--write-pages", "Saves pages that may contain your personal details."),
    ("--cookies-from-browser", "Uses your real login. Heavy use can get an account banned."),
    ("--mark-watched", "Changes your watch history."),
];

/// Values for these never go on the command line, into the saved queue, or into the preview.
const SECRETS: &[&str] = &[
    "--password", "--video-password", "--ap-password", "--twofactor", "--client-certificate-password",
];

pub fn is_managed(name: &str) -> bool {
    MANAGED.iter().any(|(n, _)| *n == name)
}
pub fn is_lookup(name: &str) -> bool {
    LOOKUPS.contains(&name)
}
pub fn lookup_needs_url(name: &str) -> bool {
    !LOOKUPS_WITHOUT_URL.contains(&name)
}
pub fn is_secret(name: &str) -> bool {
    SECRETS.contains(&name)
}

static SECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^  (\S.*):$").unwrap());
static OPTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^    (-.+?)(?:\s{2,}(.*))?$").unwrap());
static SIGNATURE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:(-\w), )?(--[\w-]+)(?: (.+))?$").unwrap());
static CHOICES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:currently supported|supported formats|supported runtimes|presets are available|currently supports|one of)(?: browsers)?(?: are)?(?: \([^)]*\))?:? ((?:"?[\w-]+"?(?: \((?:default|[^)]*)\))?(?:, (?:or )?| or )?)+)"#).unwrap()
});
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^)]*\)|[\w-]+").unwrap());

pub fn parse_help(text: &str) -> Vec<OptionDef> {
    let mut section = String::new();
    let mut raw: Vec<(String, String, String)> = Vec::new();
    for line in text.lines().map(str::trim_end) {
        if let Some(m) = SECTION.captures(line) {
            section = m[1].trim_end_matches(" Options").to_string();
        } else if section.is_empty() || section == "Preset Aliases" {
            continue;
        } else if let Some(m) = OPTION.captures(line) {
            let help = m.get(2).map_or("", |h| h.as_str());
            raw.push((section.clone(), m[1].to_string(), help.to_string()));
        } else if line.starts_with(&" ".repeat(36)) {
            if let Some((_, _, help)) = raw.last_mut() {
                // yt-dlp wraps long option names at their hyphens.
                let broken_word = help.ends_with('-') && !help.ends_with(" -");
                if !help.is_empty() && !broken_word {
                    help.push(' ');
                }
                help.push_str(line.trim());
            }
        }
    }

    let mut options: Vec<OptionDef> = raw
        .into_iter()
        .filter_map(|(section, signature, help)| {
            let m = SIGNATURE.captures(&signature)?;
            let name = m[2].to_string();
            let managed = MANAGED.iter().find(|(n, _)| *n == name);
            let kind = if managed.is_some() {
                Kind::Managed
            } else if is_lookup(&name) {
                Kind::Lookup
            } else {
                Kind::Setting
            };
            Some(OptionDef {
                short: m.get(1).map(|s| s.as_str().to_string()),
                values: m.get(3).map_or(vec![], |v| v.as_str().split(' ').map(String::from).collect()),
                choices: choices(&help),
                opposite: None,
                repeatable: help.contains("multiple times"),
                kind,
                note: managed.map(|(_, note)| *note),
                warning: WARNINGS.iter().find(|(n, _)| *n == name).map(|(_, w)| *w),
                section,
                help,
                name,
            })
        })
        .collect();

    let index: HashMap<String, usize> =
        options.iter().enumerate().map(|(i, o)| (o.name.clone(), i)).collect();
    for i in 0..options.len() {
        if let Some(positive) = options[i].name.strip_prefix("--no-").map(|rest| format!("--{rest}")) {
            if let Some(&j) = index.get(&positive) {
                options[i].opposite = Some(positive);
                options[j].opposite = Some(options[i].name.clone());
            }
        }
    }
    options
}

fn choices(help: &str) -> Vec<String> {
    let Some(m) = CHOICES.captures(help) else { return vec![] };
    let mut found: Vec<String> = Vec::new();
    for word in WORD.find_iter(&m[1]).map(|w| w.as_str()) {
        if word.starts_with('(') || word == "or" || found.iter().any(|f| f == word) {
            continue;
        }
        found.push(word.to_string());
    }
    if found.len() < 2 { vec![] } else { found }
}

pub fn parse_sites(text: &str) -> Vec<Site> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|line| match line.strip_suffix(" (CURRENTLY BROKEN)") {
            Some(name) => Site { name: name.into(), broken: true },
            None => Site { name: line.into(), broken: false },
        })
        .collect()
}

pub async fn load(ytdlp: &Path) -> Result<Catalog, String> {
    let run = |flag: &str| {
        let args = ["--ignore-config", "--encoding", "utf-8", flag].map(String::from);
        async move { process::capture(ytdlp, &args, None, Duration::from_secs(60)).await }
    };
    let (help, sites) = tokio::join!(run("--help"), run("--list-extractors"));
    let text = |o: std::io::Result<std::process::Output>| {
        o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).map_err(|e| format!("Couldn't run yt-dlp: {e}"))
    };
    let catalog = Catalog { options: parse_help(&text(help)?), sites: parse_sites(&text(sites)?) };
    if catalog.options.is_empty() {
        return Err("yt-dlp didn't list its options.".into());
    }
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Vec<OptionDef> {
        parse_help(include_str!("../tests/fixtures/help.txt"))
    }
    fn get(name: &str) -> OptionDef {
        options().into_iter().find(|o| o.name == name).unwrap_or_else(|| panic!("{name} missing"))
    }

    #[test]
    fn finds_every_option() {
        let text = include_str!("../tests/fixtures/help.txt");
        let before_presets = text.split("  Preset Aliases:").next().unwrap();
        let expected = before_presets.lines().filter(|l| l.starts_with("    -")).count();
        assert_eq!(options().len(), expected);
        assert_eq!(expected, 250);
        assert!(options().iter().all(|o| !o.help.is_empty()));
    }

    #[test]
    fn lists_match_real_options() {
        let all = options();
        let listed = MANAGED.iter().map(|(n, _)| *n).chain(LOOKUPS.iter().copied())
            .chain(WARNINGS.iter().map(|(n, _)| *n)).chain(SECRETS.iter().copied());
        for name in listed {
            assert!(all.iter().any(|o| o.name == name), "{name} is not a yt-dlp option");
        }
    }

    #[test]
    fn reads_values_and_pairs() {
        assert_eq!(get("--replace-in-metadata").values.len(), 3);
        assert_eq!(get("--print-to-file").values, ["[WHEN:]TEMPLATE", "FILE"]);
        assert!(get("--embed-subs").values.is_empty());
        assert_eq!(get("--embed-subs").opposite.as_deref(), Some("--no-embed-subs"));
        assert_eq!(get("--format").short.as_deref(), Some("-f"));
        assert!(get("--sub-langs").help.contains("--sub-langs all,-live_chat"));
    }

    #[test]
    fn suggests_known_values() {
        assert_eq!(get("--merge-output-format").choices, ["avi", "flv", "mkv", "mov", "mp4", "webm"]);
        assert_eq!(get("--convert-subs").choices, ["ass", "lrc", "srt", "vtt"]);
        assert!(get("--cookies-from-browser").choices.contains(&"firefox".to_string()));
        assert!(get("--audio-format").choices.contains(&"mp3".to_string()));
        assert_eq!(get("--fixup").choices, ["never", "warn", "detect_or_warn", "force"]);
    }

    #[test]
    fn marks_broken_sites() {
        let sites = parse_sites("20min (CURRENTLY BROKEN)\nyoutube:tab\n\n");
        assert_eq!(sites.len(), 2);
        assert!(sites[0].broken && sites[0].name == "20min" && !sites[1].broken);
    }
}
