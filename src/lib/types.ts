/** Who does the work: yt-dlp for videos, Maglev for torrents and plain files. */
export type Kind = "video" | "torrent" | "file";

export type AdvancedOption = { name: string; values: string[] };
export type PickedFormat = { id: string; video: boolean; audio: boolean };

export type JobOptions = {
  quality: string;
  format: PickedFormat | null;
  container: string;
  codec: string;
  audioOnly: boolean;
  audioFormat: string;
  subtitles: boolean;
  subtitleLangs: string;
  autoSubtitles: boolean;
  thumbnail: boolean;
  metadata: boolean;
  sponsorblock: string;
  clipStart: string;
  clipEnd: string;
  browser: string;
  cookiesFile: string;
  username: string;
  /** Sent to the backend but never sent back. */
  password?: string;
  rateLimit: string;
  onlyNew: boolean;
  wholePlaylist: boolean;
  playlistItems: string;
  isPlaylist: boolean;
  folder: string;
  filename: string;
  advanced: AdvancedOption[];
};

export type Settings = {
  folder: string;
  maxParallel: number;
  nightly: boolean;
  theme: string;
  notify: boolean;
  shareAfterDone: boolean;
  uploadLimit: string;
  options: JobOptions;
};

export type Fix = "login" | "update" | "tools" | "quality" | "retry" | "none";
export type Problem = { title: string; help: string; fix: Fix; detail: string };

export type Status = "queued" | "running" | "stopped" | "done" | "partial" | "failed";
export type Job = {
  id: string;
  kind: Kind;
  url: string;
  title: string;
  thumbnail: string | null;
  site: string;
  options: JobOptions;
  status: Status;
  activity: string;
  progress: { percent: number | null; downloaded: number | null; total: number | null; speed: number | null; eta: number | null };
  item: [number, number] | null;
  itemTitle: string | null;
  file: string | null;
  fileCount: number;
  problem: Problem | null;
};
export type NewJob = { kind: Kind; files: number[] | null; url: string; title: string; thumbnail: string | null; site: string; options: JobOptions };

export type Format = {
  id: string;
  ext: string;
  height: number | null;
  width: number | null;
  fps: number | null;
  videoCodec: string | null;
  audioCodec: string | null;
  video: boolean;
  audio: boolean;
  size: number | null;
  bitrate: number | null;
  note: string | null;
};
export type Entry = { index: number; title: string; url: string | null; duration: number | null; thumbnail: string | null; count: number | null; size: number | null };
export type Preview = {
  kind: Kind;
  size: number | null;
  isPlaylist: boolean;
  title: string;
  site: string;
  url: string;
  uploader: string | null;
  duration: number | null;
  thumbnail: string | null;
  live: boolean;
  formats: Format[];
  subtitles: string[];
  autoSubtitles: boolean;
  entries: Entry[];
  total: number | null;
};

export type ToolName = "ytdlp" | "ffmpeg" | "deno";
export type ToolStatus = { tool: ToolName; source: "app" | "system" | "missing"; path: string | null; version: string | null; byHand: string | null };

export type OptionDef = {
  name: string;
  short: string | null;
  section: string;
  values: string[];
  help: string;
  choices: string[];
  opposite: string | null;
  repeatable: boolean;
  kind: "setting" | "lookup" | "managed";
  note: string | null;
  warning: string | null;
};
export type Catalog = { options: OptionDef[]; sites: { name: string; broken: boolean }[] };
/** Where the browser extension is, for each kind of browser. */
export type ExtensionStatus = { connected: boolean; chrome: string | null; firefox: string | null };
