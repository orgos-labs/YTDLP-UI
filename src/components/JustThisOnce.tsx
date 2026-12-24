import { useState } from "react";
import { setting } from "../lib/settings";
import { bytes, formatLabel } from "../lib/text";
import type { Settings } from "../lib/types";
import { useApp } from "../stores/app";
import { type Link, useLinks } from "../stores/links";
import SettingRow from "./SettingRow";

/** The few extras people change for a single download. They start from what's saved and are forgotten afterwards. */
export default function JustThisOnce({ now, saved }: { now: Settings; saved: Settings }) {
  const { links, setJustNow } = useLinks();
  const go = useApp((s) => s.go);
  const rows = ["subtitles", ...(now.options.subtitles ? ["subtitleLangs"] : []), "thumbnail", "metadata", "sponsorblock", ...(links.some((l) => l.preview?.isPlaylist) ? ["onlyNew"] : [])];
  const exact = links.filter((l) => l.preview && !l.preview.isPlaylist && l.preview.formats.length > 1);

  return (
    <section id="just-this-once" aria-label="Options for this download" className="rounded-xl bg-panel px-5 py-2">
      <div className="divide-y divide-line">
        {rows.map((id) => <SettingRow key={id} setting={setting(id)} now={now} base={saved} resetLabel="Use my usual setting" onChange={(next) => setJustNow(next.options)} />)}
        <Part now={now} />
        {exact.map((l) => <Exact key={l.id} link={l} named={exact.length > 1} />)}
      </div>
      <p className="border-t border-line py-3 text-[13px] text-soft">
        These are for this download only. <button className="link" onClick={() => go("settings", "video")}>Change what happens every time</button>
      </p>
    </section>
  );
}

function Part({ now }: { now: Settings }) {
  const setJustNow = useLinks((s) => s.setJustNow);
  const o = now.options;
  const [whole, setWhole] = useState(!o.clipStart && !o.clipEnd);
  const set = (change: { clipStart?: string; clipEnd?: string }) => setJustNow({ ...o, ...change });
  return (
    <div className="flex min-h-14 flex-wrap items-center gap-x-6 gap-y-2 py-3">
      <label htmlFor="part" className="min-w-52 flex-1">How much to save</label>
      <div className="flex flex-col items-end gap-2">
        <select id="part" className="field" value={whole ? "all" : "part"} onChange={(e) => {
          const all = e.target.value === "all";
          setWhole(all);
          if (all) set({ clipStart: "", clipEnd: "" });
        }}>
          <option value="all">All of it</option>
          <option value="part">Only a part</option>
        </select>
        {!whole && (
          <div className="flex items-center gap-2">
            <input aria-label="Start time" className="field w-24" placeholder="0:00" value={o.clipStart} onChange={(e) => set({ clipStart: e.target.value })} />
            to
            <input aria-label="End time" className="field w-24" placeholder="the end" value={o.clipEnd} onChange={(e) => set({ clipEnd: e.target.value })} />
          </div>
        )}
      </div>
    </div>
  );
}

function Exact({ link, named }: { link: Link; named: boolean }) {
  const edit = useLinks((s) => s.edit);
  const id = `exact-${link.id}`;
  // yt-dlp lists the worst first.
  const formats = [...link.preview!.formats].reverse();
  return (
    <div className="flex min-h-14 flex-wrap items-center gap-x-6 gap-y-2 py-3">
      <label htmlFor={id} className="min-w-52 flex-1">Exact version{named && <span className="block truncate text-[13px] text-soft">{link.preview!.title}</span>}</label>
      <select id={id} className="field max-w-72" value={link.format?.id ?? ""} onChange={(e) => {
        const f = formats.find((x) => x.id === e.target.value);
        edit(link.id, { format: f ? { id: f.id, video: f.video, audio: f.audio } : null });
      }}>
        <option value="">Choose for me</option>
        {formats.map((f) => <option key={f.id} value={f.id}>{[formatLabel(f), bytes(f.size), f.video && !f.audio && "sound added"].filter(Boolean).join(" · ")}</option>)}
      </select>
    </div>
  );
}
