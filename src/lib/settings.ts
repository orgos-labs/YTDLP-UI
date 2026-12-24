import type { AdvancedOption, JobOptions, Settings } from "./types";

/**
 * Every everyday setting, described once. The settings pages, search, "Changed" marks, resets and the panel for a
 * single download are all drawn from this list.
 *
 * Some settings are stored in their own field. The rest are friendly views of a yt-dlp option and live in
 * `options.advanced`, so the same value shows up under Advanced and neither place can disagree with the other.
 */
export type PageId = "general" | "video" | "subtitles" | "details" | "files" | "network" | "signin" | "browser" | "updates" | "advanced" | "sites" | "about";

export const PAGES: { id: PageId; label: string; words: string; hidden?: boolean }[] = [
  { id: "general", label: "General", words: "presets theme" },
  { id: "video", label: "Video and audio", words: "quality format" },
  { id: "subtitles", label: "Subtitles", words: "captions" },
  { id: "details", label: "Details and artwork", words: "metadata" },
  { id: "files", label: "Files and folders", words: "storage location" },
  { id: "network", label: "Speed and network", words: "torrents proxy" },
  { id: "signin", label: "Sign-in", words: "login cookies browser password private members age account" },
  { id: "browser", label: "Browser extension", words: "firefox chrome edge brave send button add-on addon connect link" },
  { id: "updates", label: "Updates", words: "yt-dlp ffmpeg deno install version nightly tools" },
  { id: "advanced", label: "Advanced", words: "command line options" },
  { id: "about", label: "About", words: "credits license maglev thanks version" },
  { id: "sites", label: "Supported sites", words: "website list youtube", hidden: true },
];

type Value = string | boolean;
type Choice = readonly [value: string, label: string];
export type Control =
  | { type: "switch" }
  | { type: "select"; choices: readonly Choice[]; custom?: { label: string; placeholder: string; check?: "pattern" } }
  | { type: "text"; placeholder: string }
  | { type: "folder" };

export type Setting = {
  id: string;
  page: PageId;
  group: string;
  title: string;
  help?: string;
  /** Other words someone might search for. */
  words?: string;
  /** Kept behind "More" on its page. */
  extra?: boolean;
  control: Control;
  read: (s: Settings) => Value;
  write: (s: Settings, value: Value) => Settings;
  /** Why it can't be used right now, or "". */
  blocked?: (s: Settings) => string;
  /** The yt-dlp option behind it, when it is exactly one. */
  flag?: string;
};

type Store = Pick<Setting, "read" | "write" | "flag">;
type OptionKey = { [K in keyof JobOptions]: JobOptions[K] extends Value ? K : never }[keyof JobOptions] & string;
type TopKey = { [K in keyof Settings]: Settings[K] extends Value ? K : never }[keyof Settings] & string;

const option = (key: OptionKey): Store => ({
  read: (s) => s.options[key] as Value,
  write: (s, value) => ({ ...s, options: { ...s.options, [key]: value } }),
});
const app = (key: TopKey): Store => ({ read: (s) => s[key], write: (s, value) => ({ ...s, [key]: value }) });

const find = (s: Settings, name: string) => s.options.advanced.find((o) => o.name === name);
function put(s: Settings, name: string, entry: AdvancedOption | null, opposite?: string): Settings {
  const others = s.options.advanced.filter((o) => o.name !== name && o.name !== opposite);
  return { ...s, options: { ...s.options, advanced: entry ? [...others, entry] : others } };
}
const opposite = (name: string) => (name.startsWith("--no-") ? `--${name.slice(5)}` : `--no-${name.slice(2)}`);
/** On when the option is used. */
const flag = (name: string): Store => ({
  flag: name,
  read: (s) => !!find(s, name),
  write: (s, on) => put(s, name, on ? { name, values: [] } : null, opposite(name)),
});
/** On unless the "--no-" option is used. */
const unless = (name: string): Store => ({ flag: name, read: (s) => !find(s, name), write: (s, on) => flag(name).write(s, !on) });
/** Empty means yt-dlp's own default. */
const flagValue = (name: string): Store => ({
  flag: name,
  read: (s) => find(s, name)?.values[0] ?? "",
  write: (s, value) => put(s, name, value === "" ? null : { name, values: [String(value)] }),
});

const SWITCH = { type: "switch" } as const;
const select = (...choices: Choice[]): Control => ({ type: "select", choices });
const videoOnly = (s: Settings) => (s.options.audioOnly ? "Used when you save video." : "");
const needsSubtitles = (s: Settings) => (s.options.subtitles ? "" : "Turn on subtitles first.");

export const QUALITIES: readonly Choice[] = [
  ["best", "Best available"], ["2160", "4K"], ["1440", "1440p"], ["1080", "1080p (Full HD)"], ["720", "720p (HD)"], ["480", "480p"],
  ["smallest", "Smallest file"], ["compat", "Plays on any device"],
];
export const AUDIO_TYPES: readonly Choice[] = [
  ["mp3", "MP3, plays everywhere"], ["m4a", "M4A, good for Apple devices"], ["opus", "Opus, small and clear"],
  ["flac", "FLAC, large"], ["wav", "WAV, very large"], ["best", "Keep the original"],
];

export const SETTINGS: Setting[] = [
  { id: "theme", page: "general", group: "App", title: "Appearance", words: "theme dark light color", control: select(["dark", "Dark"], ["light", "Light"], ["system", "Same as your computer"]), ...app("theme") },
  { id: "notify", page: "general", group: "App", title: "Tell me when a download finishes", help: "Only when you're using another window", words: "notification alert", control: SWITCH, ...app("notify") },

  {
    id: "mode", page: "video", group: "", title: "What to save", words: "audio only music sound mp3 extract", control: select(["video", "Video"], ["audio", "Audio only"]),
    read: (s) => (s.options.audioOnly ? "audio" : "video"),
    write: (s, value) => ({ ...s, options: { ...s.options, audioOnly: value === "audio" } }),
  },
  { id: "quality", page: "video", group: "Video", title: "Quality", help: "If a video isn't available this sharp, you get the closest one below", words: "resolution 4k 1080p 720p hd", control: { type: "select", choices: QUALITIES }, blocked: videoOnly, ...option("quality") },
  {
    id: "container", page: "video", group: "Video", title: "File type", words: "container mp4 mkv webm format", control: select(["auto", "Automatic"], ["mp4", "MP4"], ["mkv", "MKV"], ["webm", "WebM"]),
    blocked: (s) => videoOnly(s) || (s.options.quality === "compat" ? "\"Plays on any device\" always makes an MP4." : ""), ...option("container"),
  },
  {
    id: "codec", page: "video", group: "Video", extra: true, title: "Video format", help: "Newer formats make smaller files but may not play on older devices", words: "codec h264 av1 vp9 hevc",
    control: select(["", "Best available"], ["h264", "H.264, plays almost everywhere"], ["vp9", "VP9"], ["av01", "AV1, smallest"]),
    blocked: (s) => videoOnly(s) || (["compat", "smallest"].includes(s.options.quality) ? "This quality chooses the format itself." : ""), ...option("codec"),
  },
  { id: "audioFormat", page: "video", group: "Audio", title: "Audio type", help: "FLAC and WAV can't sound better than what the site offers", words: "mp3 m4a opus flac wav music", control: { type: "select", choices: AUDIO_TYPES }, blocked: (s) => (s.options.audioOnly ? "" : "Used when you save audio only."), ...option("audioFormat") },
  { id: "live", page: "video", group: "Video", extra: true, title: "Record live streams from the start", help: "Otherwise recording begins at the moment you press Download. Works on YouTube, Twitch and a few others", words: "livestream", control: SWITCH, ...flag("--live-from-start") },
  { id: "precise", page: "video", group: "Video", extra: true, title: "Cut parts exactly", help: "Slower. Used when you save only part of a video", words: "clip trim keyframes range section", control: SWITCH, ...flag("--force-keyframes-at-cuts") },

  { id: "subtitles", page: "subtitles", group: "Subtitles", title: "Get subtitles", words: "captions cc", control: SWITCH, ...option("subtitles") },
  {
    id: "subtitleLangs", page: "subtitles", group: "Subtitles", title: "Languages", words: "english thai translate",
    control: { type: "select", choices: [["en.*", "English"], ["th", "Thai"], ["en.*,th", "English and Thai"], ["all,-live_chat", "Every language"]], custom: { label: "Other languages", placeholder: "Codes, like ja,ko,zh.*" } },
    blocked: needsSubtitles, ...option("subtitleLangs"),
  },
  { id: "autoSubtitles", page: "subtitles", group: "Subtitles", title: "Include automatic ones", help: "Made by a computer, so they contain mistakes", words: "generated", control: SWITCH, blocked: needsSubtitles, ...option("autoSubtitles") },
  { id: "embedSubs", page: "subtitles", group: "Subtitles", title: "Put them inside the video", help: "Turn off to get only separate files", words: "embed", control: SWITCH, blocked: (s) => needsSubtitles(s) || videoOnly(s), ...unless("--no-embed-subs") },
  { id: "subtitleType", page: "subtitles", group: "Subtitles", extra: true, title: "File type", words: "srt vtt ass lrc convert", control: select(["", "Keep the original"], ["srt", "SRT, works in most players"], ["vtt", "VTT"], ["ass", "ASS"], ["lrc", "LRC, for lyrics"]), blocked: needsSubtitles, ...flagValue("--convert-subs") },

  { id: "metadata", page: "details", group: "Inside the file", title: "Title, artist and chapters", help: "Shown by your video or music player", words: "metadata tags", control: SWITCH, ...option("metadata") },
  { id: "thumbnail", page: "details", group: "Inside the file", title: "Cover image", words: "thumbnail artwork picture embed", control: SWITCH, ...option("thumbnail") },
  { id: "sponsorblock", page: "details", group: "Inside the file", title: "Sponsor messages", help: "Uses SponsorBlock, a list made by viewers. YouTube only", words: "ads skip sponsorblock", control: select(["off", "Leave them in"], ["remove", "Cut them out"], ["mark", "Mark as chapters"]), ...option("sponsorblock") },
  { id: "splitChapters", page: "details", group: "Inside the file", extra: true, title: "Make a separate file for each chapter", words: "split album tracks", control: SWITCH, ...flag("--split-chapters") },
  { id: "saveThumbnail", page: "details", group: "Next to the file", extra: true, title: "Save the cover as a picture", words: "thumbnail jpg image", control: SWITCH, ...flag("--write-thumbnail") },
  { id: "description", page: "details", group: "Next to the file", extra: true, title: "Save the description as text", control: SWITCH, ...flag("--write-description") },

  { id: "folder", page: "files", group: "Where files go", title: "Save to", words: "download location directory path", control: { type: "folder" }, ...app("folder") },
  {
    id: "filename", page: "files", group: "Where files go", title: "Name files by", words: "filename template output organize subfolder channel",
    control: {
      type: "select",
      choices: [
        ["", "Title"], ["%(title).180B.%(ext)s", "Title only, without the video's ID"],
        ["%(uploader,channel|Unknown).80B/%(title).150B [%(id)s].%(ext)s", "Title, in a folder for each channel"],
        ["%(uploader,channel|Unknown).60B - %(title).150B [%(id)s].%(ext)s", "Channel and title"],
        ["%(upload_date>%Y-%m-%d,upload_date|)s %(title).150B [%(id)s].%(ext)s", "Date and title"],
      ],
      custom: { label: "Your own pattern", placeholder: "%(title)s.%(ext)s", check: "pattern" },
    },
    ...option("filename"),
  },
  { id: "onlyNew", page: "files", group: "Repeats", title: "Skip what I already downloaded", help: "Good for channels and playlists you come back to", words: "archive duplicate new only", control: SWITCH, ...option("onlyNew") },
  { id: "mtime", page: "files", group: "Where files go", extra: true, title: "Date files by when they were uploaded", words: "modified time", control: SWITCH, ...flag("--mtime") },
  { id: "plainNames", page: "files", group: "Where files go", extra: true, title: "Use only simple characters in names", help: "For devices that can't read other alphabets or spaces", words: "restrict ascii", control: SWITCH, ...flag("--restrict-filenames") },

  {
    id: "maxParallel", page: "network", group: "Speed", title: "Downloads at the same time", words: "concurrent queue parallel", control: select(...["1", "2", "3", "4", "5", "6", "8", "10"].map((n): Choice => [n, n])),
    read: (s) => String(s.maxParallel), write: (s, value) => ({ ...s, maxParallel: Number(value) }),
  },
  { id: "rateLimit", page: "network", group: "Speed", title: "Speed limit", help: "For each download", words: "bandwidth throttle slow", control: { type: "select", choices: [["", "No limit"], ["500K", "500 KB/s"], ["1M", "1 MB/s"], ["2M", "2 MB/s"], ["5M", "5 MB/s"], ["10M", "10 MB/s"]], custom: { label: "Another speed", placeholder: "Like 750K or 3M" } }, ...option("rateLimit") },
  { id: "fragments", page: "network", group: "Speed", extra: true, title: "Parts to fetch at once", help: "More can be faster, but some sites may block you for it", words: "fragments connections concurrent faster", control: select(["1", "1, gentlest"], ["", "4, recommended"], ["8", "8"], ["16", "16"]), ...flagValue("--concurrent-fragments") },
  { id: "sleep", page: "network", group: "Speed", extra: true, title: "Wait between downloads", help: "Helps when a site says you're going too fast", words: "sleep pause rate limit 429", control: select(["", "Don't wait"], ["5", "5 seconds"], ["10", "10 seconds"], ["30", "30 seconds"], ["60", "1 minute"]), ...flagValue("--sleep-interval") },
  { id: "proxy", page: "network", group: "Connection", title: "Proxy", help: "Leave empty to connect directly. Torrents and files need a SOCKS5 proxy", words: "vpn socks http tunnel country", control: { type: "text", placeholder: "socks5://127.0.0.1:1080" }, ...flagValue("--proxy") },
  { id: "retries", page: "network", group: "Connection", extra: true, title: "Tries before giving up", words: "retries retry", control: select(["3", "3"], ["", "10, recommended"], ["30", "30"], ["infinite", "Never give up"]), ...flagValue("--retries") },
  { id: "timeout", page: "network", group: "Connection", extra: true, title: "Wait for a site to answer", words: "timeout socket", control: select(["10", "10 seconds"], ["", "20 seconds, recommended"], ["60", "1 minute"], ["180", "3 minutes"]), ...flagValue("--socket-timeout") },
  { id: "share", page: "network", group: "Torrents", title: "Keep sharing after a torrent finishes", help: "Uploads to others until you close the app. While a torrent downloads, it always shares the parts it has", words: "seed seeding upload bittorrent magnet", control: SWITCH, ...app("shareAfterDone") },
  { id: "uploadLimit", page: "network", group: "Torrents", title: "Upload limit", words: "seed torrent upload speed", control: select(["", "No limit"], ["100K", "100 KB/s"], ["500K", "500 KB/s"], ["1M", "1 MB/s"], ["5M", "5 MB/s"]), ...app("uploadLimit") },
];

export const setting = (id: string) => SETTINGS.find((s) => s.id === id)!;
export const isChanged = (s: Setting, now: Settings, defaults: Settings) => s.read(now) !== s.read(defaults);

const SIGN_IN = ["browser", "cookiesFile", "username"] as const;
/** How many settings on a page differ from a fresh install. */
export function changedOn(page: PageId, now: Settings, defaults: Settings): number {
  if (page === "advanced") return new Set(now.options.advanced.map((o) => o.name)).size;
  if (page === "signin") return SIGN_IN.filter((k) => now.options[k]).length;
  return SETTINGS.filter((s) => s.page === page && isChanged(s, now, defaults)).length;
}

export function searchSettings(text: string): Setting[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const score = (s: Setting) => {
    const [title, rest] = [s.title.toLowerCase(), `${s.title} ${s.help ?? ""} ${s.words ?? ""} ${s.group} ${s.flag ?? ""}`.toLowerCase()];
    return words.every((w) => rest.includes(w)) ? (words.every((w) => title.includes(w)) ? 2 : 1) : 0;
  };
  return SETTINGS.map((s) => [score(s), s] as const).filter(([n]) => n).sort((a, b) => b[0] - a[0]).map(([, s]) => s);
}

/** Starting points for common needs. Each one only touches the settings it names. */
export const PRESETS: { id: string; title: string; help: string; values: Record<string, Value> }[] = [
  { id: "everyday", title: "Everyday", help: "Best quality video", values: { mode: "video", quality: "best", container: "auto", codec: "", subtitles: false, thumbnail: false, metadata: true, description: false } },
  { id: "anywhere", title: "Any device", help: "MP4 for phones, TVs and older computers", values: { mode: "video", quality: "compat", subtitles: false, thumbnail: false, metadata: true, description: false } },
  { id: "music", title: "Music", help: "MP3 with the cover and artist", values: { mode: "audio", audioFormat: "mp3", subtitles: false, thumbnail: true, metadata: true, description: false } },
  { id: "small", title: "Save space", help: "720p video", values: { mode: "video", quality: "720", container: "auto", codec: "", subtitles: false, thumbnail: false, metadata: true, description: false } },
  { id: "archive", title: "Keep everything", help: "Best quality, all subtitles, cover and description", values: { mode: "video", quality: "best", container: "mkv", codec: "", subtitles: true, subtitleLangs: "all,-live_chat", thumbnail: true, metadata: true, description: true } },
];
export const applyPreset = (values: Record<string, Value>, s: Settings) => Object.entries(values).reduce((now, [id, v]) => setting(id).write(now, v), s);
export const usesPreset = (values: Record<string, Value>, s: Settings) => Object.entries(values).every(([id, v]) => setting(id).read(s) === v);

/** yt-dlp's group names, in plainer words. A group added in a later version keeps its own name. */
export const GROUP_NAMES: Record<string, string> = {
  "Geo-restriction": "Location limits", "Video Selection": "Which videos to download", Download: "How downloads run",
  Filesystem: "Files and folders", Thumbnail: "Cover images", "Internet Shortcut": "Shortcut files",
  "Verbosity and Simulation": "Logs and test runs", Workarounds: "Fixes for difficult sites", "Video Format": "Quality and formats",
  Subtitle: "Subtitles", Authentication: "Sign-in", "Post-Processing": "After downloading", Extractor: "Settings for certain sites",
};
const TITLES: Record<string, string> = {
  "--xff": "Pretend to be in another country", "--ap-mso": "TV provider", "--ap-username": "TV provider username", "--ap-password": "TV provider password",
  "--ap-list-mso": "List TV providers", "--mtime": "Use the upload date as the file date", "--exec": "Run a command afterwards", "--xattrs": "Write details as file attributes",
  "--netrc": "Read logins from a .netrc file", "--netrc-cmd": "Get logins from a command", "--rm-cache-dir": "Clear yt-dlp's cache", "--part": "Use .part files while downloading",
  "--js-runtimes": "JavaScript program to use", "--format": "Exact format", "--format-sort": "What counts as best quality", "--output": "File name pattern", "--paths": "Folders",
  "--match-filters": "Only download videos that match", "--break-match-filters": "Stop at the first video that doesn't match", "--sub-langs": "Subtitle languages",
  "--limit-rate": "Speed limit", "--throttled-rate": "Restart when slower than", "--extractor-args": "Extra settings for one site", "--impersonate": "Pretend to be a browser",
  "--add-headers": "Extra request headers", "--force-ipv4": "Use IPv4 only", "--force-ipv6": "Use IPv6 only", "--parse-metadata": "Fill in details from other details",
  "--replace-in-metadata": "Replace text in the details", "--concat-playlist": "Join a playlist into one file", "--fixup": "Repair faulty files",
};
export function optionTitle(name: string): string {
  const plain = name.slice(2).replaceAll("-", " ").replace(/\bsubs\b/, "subtitles").replace(/\bsub\b/, "subtitle").replace(/\bdir\b/, "folder").replace(/\burl\b/g, "link").replace(/\bjson\b/g, "JSON").replace(/\bhls\b/, "HLS").replace(/\bmpd\b/, "MPD");
  return TITLES[name] ?? plain[0]!.toUpperCase() + plain.slice(1);
}
/** Plain descriptions for options people are likely to open. The rest use the first sentence of yt-dlp's own text. */
const PLAIN: Record<string, string> = {
  "--ignore-errors": "Count a download as finished even if a later step fails", "--abort-on-error": "Stop the whole playlist when one item fails",
  "--use-extractors": "Choose which site readers yt-dlp may use", "--default-search": "Where to search when you type words", "--flat-playlist": "List a playlist without looking at each video",
  "--live-from-start": "Record a live stream from its beginning", "--wait-for-video": "Wait for a planned stream to begin", "--mark-watched": "Mark videos as watched on your account",
  "--proxy": "Connect through another computer", "--socket-timeout": "How long to wait for a site to answer", "--source-address": "Which of your network addresses to use",
  "--impersonate": "Look like a normal browser to sites that block downloaders", "--xff": "May get around country limits on some sites", "--playlist-items": "Which numbers of a playlist to download",
  "--min-filesize": "Skip files smaller than this", "--max-filesize": "Skip files larger than this", "--date": "Only videos uploaded on this day", "--datebefore": "Only videos uploaded on or before this day",
  "--dateafter": "Only videos uploaded on or after this day", "--match-filters": "For example, only videos longer than ten minutes", "--age-limit": "Only videos suitable for this age",
  "--download-archive": "Keep a list of downloaded videos in a file you choose", "--max-downloads": "Stop after this many files", "--concurrent-fragments": "How many parts of one video to fetch together",
  "--limit-rate": "The fastest a download may go", "--throttled-rate": "Get a new link when a site slows you down", "--retries": "How often to try again after a problem",
  "--playlist-random": "Download a playlist in random order", "--download-sections": "Save only some chapters or times", "--downloader": "Use another download program",
  "--paths": "Separate folders for finished and unfinished files", "--output": "How files are named", "--restrict-filenames": "Use only plain letters and numbers in names", "--windows-filenames": "Avoid characters Windows doesn't allow",
  "--trim-filenames": "Shorten long file names", "--force-overwrites": "Replace files that already exist", "--continue": "Carry on with files that were only partly downloaded", "--mtime": "The file shows when the video was uploaded, not when you saved it",
  "--write-description": "Save the description as a text file", "--write-info-json": "Save everything known about the video in a data file", "--write-comments": "Save the comments too",
  "--cookies": "Sign in with cookies from a file", "--cookies-from-browser": "Sign in with the cookies of your browser", "--write-thumbnail": "Save the cover as a picture", "--write-all-thumbnails": "Save every size of the cover",
  "--add-headers": "Send extra information with each request", "--sleep-interval": "Pause before each download", "--sleep-requests": "Pause between requests to a site", "--format": "Pick versions by their yt-dlp codes",
  "--format-sort": "Which matters most: size, sharpness, format and so on", "--merge-output-format": "File type used when video and sound are joined", "--prefer-free-formats": "Prefer WebM over MP4 at the same quality",
  "--write-subs": "Save subtitles as separate files", "--write-auto-subs": "Save computer-made subtitles", "--sub-langs": "Which languages to save", "--convert-subs": "Change the subtitle file type",
  "--username": "Account name for the site", "--password": "Password for the site", "--twofactor": "Your two-step code", "--video-password": "Password for this one video",
  "--extract-audio": "Keep only the sound", "--audio-format": "File type for sound", "--audio-quality": "0 is best, 10 is smallest, or a bitrate like 128K", "--remux-video": "Change the file type without losing quality",
  "--recode-video": "Convert the video, which takes longer", "--keep-video": "Keep the separate files after joining them", "--embed-subs": "Put subtitles inside the video", "--embed-thumbnail": "Put the cover inside the file",
  "--embed-metadata": "Put the title, artist and more inside the file", "--embed-chapters": "Put chapter marks inside the video", "--split-chapters": "Make one file for each chapter", "--remove-chapters": "Cut out chapters by name",
  "--force-keyframes-at-cuts": "Cut at the exact moment, which takes longer", "--sponsorblock-mark": "Mark sponsor messages as chapters", "--sponsorblock-remove": "Cut sponsor messages out",
};
/** One short line about an option. */
export const plainHelp = (o: { name: string; help: string }) => PLAIN[o.name] ?? shortHelp(o.help);

/** The first sentence, without notes meant for the command line. */
export function shortHelp(help: string): string {
  const clean = help.replace(/\s*\((?:Alias|default)[^)]*\)/gi, "").trim();
  return /^.*?[.;](?=\s+[A-Z(]|$)/.exec(clean)?.[0].replace(/[.;]$/, "") ?? clean;
}
