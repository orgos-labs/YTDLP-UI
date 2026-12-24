import type { Format } from "./types";

export function bytes(n: number | null): string {
  if (n === null) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) {
    n /= 1000;
    i++;
  }
  return `${n.toFixed(i > 1 && n < 100 ? 1 : 0)} ${units[i]}`;
}

export function duration(seconds: number | null): string {
  if (seconds === null) return "";
  const s = Math.round(seconds);
  const [h, m] = [Math.floor(s / 3600), Math.floor((s % 3600) / 60)];
  const two = (n: number) => String(n).padStart(2, "0");
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

export function timeLeft(seconds: number): string {
  if (seconds < 60) return `${Math.max(1, Math.round(seconds))} s left`;
  if (seconds < 3600) return `${Math.round(seconds / 60)} min left`;
  return `${Math.floor(seconds / 3600)} h ${Math.round((seconds % 3600) / 60)} min left`;
}

export function hostOf(url: string): string {
  if (url.startsWith("ytsearch")) return "YouTube";
  if (isTorrent(url)) return "torrent";
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

/** Magnet links and .torrent files, on the web or on this computer. */
export function isTorrent(link: string): boolean {
  return /^magnet:/i.test(link) || /\.torrent(?:[?#]|$)/i.test(link);
}

/** Splits pasted text into links. Words that aren't links become one YouTube search. */
export function readLinks(text: string): string[] {
  const words = text.split(/[\s<>"]+/).filter(Boolean);
  const links = words.flatMap((w) => {
    if (/^magnet:\?./i.test(w)) return [w];
    if (/^https?:\/\/./i.test(w) || /^[a-z]+search\w*:./i.test(w)) return [w];
    return /^(?:[a-z0-9-]+\.)+[a-z]{2,}(?:[/:?#]\S*)?$/i.test(w) ? [`https://${w}`] : [];
  });
  if (links.length) return [...new Set(links)];
  return words.length ? [`ytsearch10:${words.join(" ")}`] : [];
}

/** YouTube links can name both a video and the playlist it was opened from. */
export function isVideoInPlaylist(url: string): boolean {
  try {
    const u = new URL(url);
    const youtube = /(^|\.)(youtube\.com|youtu\.be)$/.test(u.hostname);
    return youtube && u.searchParams.has("list") && (u.searchParams.has("v") || u.hostname === "youtu.be");
  } catch {
    return false;
  }
}

/** [1,2,3,7] becomes "1:3,7", the form yt-dlp's --playlist-items takes. */
export function itemRanges(indexes: number[]): string {
  const sorted = [...indexes].sort((a, b) => a - b);
  const ranges: [number, number][] = [];
  for (const i of sorted) {
    const last = ranges.at(-1);
    if (last && i === last[1] + 1) last[1] = i;
    else ranges.push([i, i]);
  }
  return ranges.map(([a, b]) => (a === b ? `${a}` : `${a}:${b}`)).join(",");
}

/**
 * Codec names people may have seen, instead of tags like "avc1.640028".
 * Adapted from formats.ts in imsyy/yt-dlp-gui (MIT, Copyright (c) 2026 imsyy).
 */
const CODECS: [RegExp, string][] = [
  [/^(avc1|avc3|h264)/, "H.264"], [/^(hev1|hvc1|h265|hevc)/, "H.265"], [/^(av01|av1)/, "AV1"], [/^(vp09|vp9)/, "VP9"],
  [/^vp0?8/, "VP8"], [/^(mp4a|aac)/, "AAC"], [/^opus/, "Opus"], [/^vorbis/, "Vorbis"], [/^mp3/, "MP3"],
  [/^(ec-3|eac3)/, "E-AC-3"], [/^(ac-3|ac3)/, "AC-3"],
];
export function codecName(codec: string): string {
  const known = CODECS.find(([tag]) => tag.test(codec.toLowerCase()));
  return known ? known[1] : codec.split(".")[0]!.toUpperCase();
}

/**
 * Says what is wrong with a file name pattern, or "" when it's fine.
 * Adapted from output-template.ts in imsyy/yt-dlp-gui (MIT, Copyright (c) 2026 imsyy).
 */
export function patternProblem(pattern: string): string {
  const text = pattern.trim();
  for (let i = 0; i < text.length; i++) {
    if (text[i] !== "%") continue;
    if (text[i + 1] === "%") {
      i++;
      continue;
    }
    if (text[i + 1] !== "(") return "Write %% to put a percent sign in the name.";
    const close = text.indexOf(")", i);
    if (close === -1) return "One of the %( parts is missing its closing bracket.";
    const type = /^[-+ #0-9.*]*(.?)/.exec(text.slice(close + 1))![1]!;
    if (!type || !"diouxXeEfFgGcrsBjhlqDSU".includes(type)) return `Add an s after ${text.slice(i, close + 1)}.`;
    i = close;
  }
  return text && !text.endsWith(".%(ext)s") ? "End the name with .%(ext)s so the file opens in the right app." : "";
}

/** Vertical videos are named by their short side, the way yt-dlp's "res" works. */
export function resolution(f: Format): number | null {
  if (f.height === null) return null;
  return f.width === null ? f.height : Math.min(f.height, f.width);
}

export function formatLabel(f: Format): string {
  const res = resolution(f);
  const main = f.video ? (res ? `${res}p${f.fps && f.fps > 30 ? Math.round(f.fps) : ""}` : (f.note ?? "Video")) : "Audio";
  const codec = [f.videoCodec, f.audioCodec].filter(Boolean).map((c) => codecName(c!)).join(" + ");
  const rate = !f.video && f.bitrate ? `${Math.round(f.bitrate)} kbps` : "";
  return [main, f.ext, codec, rate].filter(Boolean).join(" · ");
}
