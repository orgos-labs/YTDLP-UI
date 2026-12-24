import { PAGES } from "../lib/settings";

const PROJECTS = [
  { name: "yt-dlp", by: "the yt-dlp contributors", what: "Reads sites and downloads videos.", url: "github.com/yt-dlp/yt-dlp", license: "Unlicense" },
  { name: "Maglev", by: "Harsh Dayal (Kaos599) and contributors", what: "Its engine downloads torrents and files here. The copy in this app was changed to run on Windows.", url: "github.com/Kaos599/Maglev", license: "GPL-3.0" },
  { name: "yt-dlp GUI", by: "imsyy", what: "File name checks, format names, clip progress and cookie checks are adapted from it.", url: "github.com/imsyy/yt-dlp-gui", license: "MIT" },
  { name: "rqbit", by: "Igor Katson", what: "The torrent library inside Maglev's engine.", url: "github.com/ikatson/rqbit", license: "Apache-2.0" },
  { name: "FFmpeg", by: "the FFmpeg developers", what: "Joins and converts video and sound.", url: "ffmpeg.org", license: "GPL" },
  { name: "Deno", by: "the Deno authors", what: "Helps yt-dlp read YouTube.", url: "deno.com", license: "MIT" },
];

export default function About() {
  return (
    <>
      <h1 className="text-xl font-semibold">{PAGES.find((p) => p.id === "about")!.label}</h1>
      <p className="mt-1 max-w-[60ch] text-soft">yt-dlp UI is free software under the GNU General Public License, version 3. It comes with no warranty. Only download what you have the right to.</p>
      <h2 className="mt-8 border-b border-line pb-1.5 text-[13px] font-semibold text-soft">Built with the work of others</h2>
      <ul className="divide-y divide-line">
        {PROJECTS.map((p) => (
          <li key={p.name} className="py-3">
            <h3>{p.name} <span className="text-soft">by {p.by}</span></h3>
            <p className="max-w-[60ch] text-[13px] text-soft">{p.what}</p>
            <p className="text-[13px] text-soft select-text">{p.url} · {p.license}</p>
          </li>
        ))}
      </ul>
    </>
  );
}
