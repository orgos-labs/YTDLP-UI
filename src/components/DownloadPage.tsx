import { SlidersHorizontal } from "lucide-react";
import { useState } from "react";
import { AUDIO_TYPES, isChanged, QUALITIES, setting } from "../lib/settings";
import { resolution } from "../lib/text";
import type { Settings } from "../lib/types";
import { useApp } from "../stores/app";
import { isReady, useLinks } from "../stores/links";
import { Segments } from "./controls";
import Downloads from "./Downloads";
import JustThisOnce from "./JustThisOnce";
import PreviewCard from "./PreviewCard";
import SetupNotice from "./SetupNotice";
import UrlBar from "./UrlBar";

export default function DownloadPage() {
  const { links, justNow, setAlways, download } = useLinks();
  const saved = useApp((s) => s.settings)!;
  const hasJobs = useApp((s) => s.jobs.length > 0);
  const [open, setOpen] = useState(false);

  const now: Settings = { ...saved, options: { ...saved.options, ...justNow } };
  const o = now.options;
  const ready = links.filter(isReady);
  const checking = links.some((l) => !l.preview && !l.problem);
  const count = ready.reduce((n, l) => n + (l.preview!.isPlaylist ? l.picked.size : 1), 0);
  // Playlists longer than the preview download in full when everything is ticked, so the shown number would be wrong.
  const longer = ready.some((l) => l.preview!.total && l.picked.size === l.preview!.entries.length);
  const videos = links.filter((l) => l.preview?.kind === "video");
  // Quality means nothing for a torrent or a plain file.
  const showChoices = videos.length > 0 || !links.some((l) => l.preview);
  const allExact = videos.length > 0 && videos.every((l) => l.format);

  const heights = videos.flatMap((l) => (l.preview && !l.preview.isPlaylist ? l.preview.formats.map(resolution) : [])).filter((h) => h !== null);
  const top = heights.length ? Math.max(...heights) : null;
  const tooHigh = !o.audioOnly && !allExact && top !== null && Number(o.quality) > top;
  const changes = ["subtitles", "thumbnail", "metadata", "sponsorblock", "onlyNew"].filter((id) => isChanged(setting(id), now, saved)).length + (o.clipStart || o.clipEnd ? 1 : 0) + (videos.some((l) => l.format) ? 1 : 0);

  return (
    <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
      <div className={`mx-auto max-w-[680px] px-6 pb-10 ${links.length || hasJobs ? "pt-8" : "pt-[16vh]"}`}>
        <div className="space-y-5">
          <SetupNotice />
          {!links.length && !hasJobs && <h1 className="text-center text-2xl font-semibold">What do you want to download?</h1>}
          <UrlBar />
          {links.map((l) => <PreviewCard key={l.id} link={l} />)}

          <div className="flex flex-wrap items-center gap-3">
            {showChoices && (
              <>
                <Segments label="What to save" value={o.audioOnly ? "audio" : "video"} options={[["video", "Video"], ["audio", "Audio"]]} onChange={(v) => setAlways({ audioOnly: v === "audio" })} />
                <select aria-label={o.audioOnly ? "Audio type" : "Quality"} className="field h-10 min-w-44" disabled={allExact}
                  value={o.audioOnly ? o.audioFormat : o.quality} onChange={(e) => setAlways(o.audioOnly ? { audioFormat: e.target.value } : { quality: e.target.value })}>
                  {(o.audioOnly ? AUDIO_TYPES : QUALITIES).map(([id, label]) => <option key={id} value={id}>{label}</option>)}
                </select>
                <button className="btn h-10" aria-expanded={open} aria-controls="just-this-once" onClick={() => setOpen(!open)}>
                  <SlidersHorizontal size={16} />Options{changes > 0 && <span className="text-accent">({changes})</span>}
                </button>
              </>
            )}
            <button className="btn btn-main ml-auto h-10 min-w-32 px-6" disabled={!count} onClick={() => void download().then(() => setOpen(false))}>
              {checking && !count ? "Checking…" : longer ? "Download all" : count > 1 ? `Download ${count}` : "Download"}
            </button>
          </div>
          {tooHigh && <p className="text-[13px] text-soft">The sharpest available is {top}p, so you'll get that.</p>}
          {allExact && <p className="text-[13px] text-soft">You picked an exact version in Options, so the quality isn't used.</p>}
          {open && showChoices && <JustThisOnce now={now} saved={saved} />}
        </div>
        <Downloads />
      </div>
    </div>
  );
}
