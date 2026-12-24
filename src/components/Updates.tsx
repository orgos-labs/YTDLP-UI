import { useEffect, useState } from "react";
import { api, toProblem } from "../lib/api";
import { bytes } from "../lib/text";
import type { ToolName, ToolStatus } from "../lib/types";
import { useApp } from "../stores/app";
import { Toggle } from "./controls";
import { Title } from "./SettingsPage";

export const TOOLS: Record<ToolName, { name: string; purpose: string; megabytes: number }> = {
  ytdlp: { name: "yt-dlp", purpose: "Reads sites and downloads from them", megabytes: 24 },
  ffmpeg: { name: "ffmpeg", purpose: "Joins video and sound, and converts files", megabytes: 206 },
  deno: { name: "Deno", purpose: "Needed for full YouTube support", megabytes: 44 },
};

export default function Updates() {
  const { tools, settings, change, go } = useApp();
  const nightly = settings!.nightly;
  const [latest, setLatest] = useState({ version: "", error: "" });
  const [asked, setAsked] = useState(0);

  useEffect(() => {
    let current = true;
    setLatest({ version: "", error: "" });
    api.latestYtdlp(nightly).then(
      (version) => { if (current) setLatest({ version, error: "" }); },
      (e) => { if (current) setLatest({ version: "", error: toProblem(e).title }); },
    );
    return () => { current = false; };
  }, [nightly, asked]);

  return (
    <>
      <Title id="updates" help="Sites change often. If a download stops working, updating yt-dlp usually fixes it." />
      <ul className="divide-y divide-line">
        {tools?.map((t) => <ToolRow key={t.tool} status={t} latest={t.tool === "ytdlp" ? latest : undefined} recheck={() => setAsked(asked + 1)} />) ?? <li className="py-4 text-soft">Looking for tools…</li>}
      </ul>
      <div className="flex min-h-14 items-center gap-6 border-t border-line py-3">
        <label htmlFor="nightly" className="flex-1">Get yt-dlp updates early
          <span id="nightly-help" className="block text-[13px] text-soft">Fixes for broken sites arrive sooner, with a little less testing. Press Update after changing this.</span>
        </label>
        <Toggle id="nightly" describedBy="nightly-help" on={nightly} onChange={(v) => change({ nightly: v })} />
      </div>
      <p className="border-t border-line py-4"><button className="link" onClick={() => go("settings", "sites")}>See which sites are supported</button></p>
    </>
  );
}

function ToolRow({ status, latest, recheck }: { status: ToolStatus; latest?: { version: string; error: string }; recheck: () => void }) {
  const { installing, install } = useApp();
  const { name, purpose, megabytes } = TOOLS[status.tool];
  const busy = installing?.tool === status.tool;
  const missing = status.source === "missing";
  const current = latest?.version && latest.version === status.version;

  return (
    <li className="py-3.5">
      <div className="flex items-center gap-6">
        <div className="min-w-0 flex-1">
          <h2>{name} <span className="text-[13px] text-soft select-text" title={status.path ?? undefined}>{status.version}</span></h2>
          <p className="text-[13px] text-soft">{purpose}</p>
          {missing && <p className="text-[13px] text-bad">Not installed</p>}
          {missing && status.byHand && <p className="max-w-[52ch] text-[13px] select-text">{status.byHand}</p>}
          {latest && !missing && (
            <p className="text-[13px]">
              {latest.error ? <span className="text-soft">{latest.error} <button className="link" onClick={recheck}>Check again</button></span>
                : !latest.version ? <span className="text-soft">Checking for updates…</span>
                : current ? <span className="text-good">Up to date</span>
                : <span className="text-warn">Version {latest.version} is available</span>}
            </p>
          )}
        </div>
        {!status.byHand && <button className={`btn ${missing || (latest?.version && !current) ? "btn-main" : ""}`} disabled={!!installing || !!current} onClick={() => void install([status.tool])}>
          {missing ? `Install (${megabytes} MB)` : latest ? "Update" : "Get the newest"}
        </button>}
      </div>
      {busy && (
        <div className="mt-3">
          <div className="h-1 overflow-hidden rounded-full bg-well">
            <div className="h-full bg-accent" style={{ width: `${installing.total ? (installing.done / installing.total) * 100 : 0}%` }} />
          </div>
          <p className="mt-1 text-[13px] text-soft tabular-nums" role="status">
            {installing.total && installing.done === installing.total ? "Checking and unpacking…" : `${bytes(installing.done)}${installing.total ? ` of ${bytes(installing.total)}` : ""}`}
          </p>
        </div>
      )}
    </li>
  );
}
