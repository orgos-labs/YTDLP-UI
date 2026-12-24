import { File, Magnet, X } from "lucide-react";
import { bytes, duration, hostOf, isTorrent, isVideoInPlaylist } from "../lib/text";
import type { Preview } from "../lib/types";
import { type Link, useLinks } from "../stores/links";
import { Thumb } from "./controls";
import ProblemHelp from "./ProblemHelp";

export default function PreviewCard({ link }: { link: Link }) {
  const { drop, check } = useLinks();
  const { preview: p, problem } = link;

  return (
    <article className="rounded-xl bg-panel p-3">
      <div className="flex gap-3">
        {!problem && <Thumb src={p?.thumbnail ?? null} className="h-[72px] w-32">{p?.kind === "torrent" ? <Magnet size={24} /> : p?.kind === "file" ? <File size={24} /> : null}</Thumb>}
        <div className="min-w-0 flex-1 py-0.5">
          {p && (
            <>
              <h3 className="line-clamp-2 font-semibold select-text">{p.title}</h3>
              <p className="truncate text-[13px] text-soft">
                {[p.site, p.uploader, p.live ? "Live now" : duration(p.duration), p.isPlaylist && `${p.total ?? p.entries.length} items`, bytes(p.size)].filter(Boolean).join(" · ")}
              </p>
            </>
          )}
          {!p && !problem && (
            <div role="status">
              <p>{isTorrent(link.url) ? "Looking for people sharing this…" : `Looking at ${hostOf(link.url)}…`}</p>
              <p className="truncate text-[13px] text-soft">{link.url}</p>
            </div>
          )}
          {problem && (
            <div className="pl-2">
              <p className="mb-1 truncate text-[13px] text-soft">{link.url}</p>
              <ProblemHelp problem={problem} onRetry={() => void check(link.id)} />
            </div>
          )}
        </div>
        <button aria-label="Remove link" className="icon-btn" onClick={() => drop(link.id)}><X size={16} /></button>
      </div>
      {isVideoInPlaylist(link.url) && (p || problem) && (
        <p className="mt-2 text-[13px] text-soft">
          {link.wholePlaylist ? "Showing the whole playlist. " : "This video is also in a playlist. "}
          <button className="link" onClick={() => void check(link.id, !link.wholePlaylist)}>{link.wholePlaylist ? "Just the video" : "Load the whole playlist"}</button>
        </p>
      )}
      {p && (p.isPlaylist || p.entries.length > 1) && <Items link={link} preview={p} />}
    </article>
  );
}

function Items({ link, preview: p }: { link: Link; preview: Preview }) {
  const edit = useLinks((s) => s.edit);
  const all = link.picked.size === p.entries.length;
  const toggle = (index: number) => {
    const picked = new Set(link.picked);
    if (!picked.delete(index)) picked.add(index);
    edit(link.id, { picked });
  };
  return (
    <div className="mt-3 border-t border-line pt-2">
      <label className="flex items-center gap-2.5 px-1 py-1">
        <input type="checkbox" className="size-4 accent-accent" checked={all} ref={(el) => { if (el) el.indeterminate = !all && link.picked.size > 0; }}
          onChange={() => edit(link.id, { picked: new Set(all ? [] : p.entries.map((e) => e.index)) })} />
        <span className="font-semibold">{all ? "All selected" : `${link.picked.size} of ${p.entries.length} selected`}</span>
      </label>
      {p.total && <p className="px-1 text-[13px] text-soft">Showing the first {p.entries.length} of {p.total}. Keep all selected to download every item.</p>}
      <ul className="max-h-64 overflow-y-auto">
        {p.entries.map((e) => (
          <li key={e.index} className="[content-visibility:auto] [contain-intrinsic-height:32px]">
            <label className="flex h-8 items-center gap-2.5 rounded px-1 hover:bg-well">
              <input type="checkbox" className="size-4 accent-accent" checked={link.picked.has(e.index)} onChange={() => toggle(e.index)} />
              {p.isPlaylist && <span className="w-7 flex-none text-right text-soft tabular-nums">{e.index}</span>}
              <span className="min-w-0 flex-1 truncate" title={e.title}>{e.title}</span>
              <span className="text-[13px] text-soft tabular-nums">{e.count !== null ? `${e.count} items` : e.size !== null ? bytes(e.size) : duration(e.duration)}</span>
            </label>
          </li>
        ))}
      </ul>
    </div>
  );
}
