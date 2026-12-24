import { CirclePause, CirclePlay, Copy, Ellipsis, File, FileText, FolderOpen, Magnet, Play, RotateCw, Trash2 } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { bytes, timeLeft } from "../lib/text";
import type { Job } from "../lib/types";
import { useApp } from "../stores/app";
import { Thumb } from "./controls";
import ProblemHelp from "./ProblemHelp";

type Run = (task: Promise<void>) => void;

export default function Downloads() {
  const { jobs, say } = useApp();
  const ids = (...statuses: Job["status"][]) => jobs.filter((j) => statuses.includes(j.status)).map((j) => j.id);
  const [active, stopped, finished] = [ids("running", "queued"), ids("stopped"), ids("done")];
  const run: Run = (task) => void task.catch(say);
  if (!jobs.length) return null;

  return (
    <section aria-label="Downloads" className="mt-10">
      <div className="flex min-h-8 items-center gap-4 border-b border-line pb-2 text-[13px]">
        <h2 className="flex-1 text-sm font-semibold">Downloads</h2>
        {active.length > 1 && <button className="text-soft hover:text-ink" onClick={() => run(api.stop(active))}>Stop all</button>}
        {!active.length && stopped.length > 1 && <button className="text-soft hover:text-ink" onClick={() => run(api.resume(stopped))}>Resume all</button>}
        {finished.length > 0 && <button className="text-soft hover:text-ink" onClick={() => run(api.remove(finished))}>Clear finished</button>}
        <button className="text-soft hover:text-ink" onClick={() => run(api.openFolder())}>Open folder</button>
      </div>
      <ul className="divide-y divide-line">{[...jobs].reverse().map((j) => <JobRow key={j.id} job={j} run={run} />)}</ul>
    </section>
  );
}

function JobRow({ job, run }: { job: Job; run: Run }) {
  const say = useApp((s) => s.say);
  const [showLog, setShowLog] = useState(false);
  const { status, progress: p } = job;
  const active = status === "running";
  const failed = status === "failed" || status === "partial";
  const retry = () => run(api.resume([job.id], job.problem?.fix === "login" ? useApp.getState().settings!.options : undefined));
  const facts = [
    job.activity,
    active && job.item && `${job.item[0]} of ${job.item[1]}`,
    active && p.percent !== null && `${Math.floor(p.percent)}%`,
    active && p.percent === null && p.downloaded && bytes(p.downloaded),
    active && p.speed && `${bytes(p.speed)}/s`,
    active && p.eta && timeLeft(p.eta),
  ].filter(Boolean);

  const main =
    active || status === "queued" ? { label: "Stop", icon: <CirclePause size={20} />, act: () => run(api.stop([job.id])) }
    : status === "stopped" ? { label: "Resume", icon: <CirclePlay size={20} />, act: retry }
    : failed ? { label: "Try again", icon: <RotateCw size={18} />, act: retry }
    : job.file ? { label: "Show in folder", icon: <FolderOpen size={19} />, act: () => run(api.showFile(job.id)) }
    : null;

  return (
    <li className="py-3">
      <div className="flex items-center gap-3">
        <Thumb src={job.thumbnail} className="h-11 w-[78px]">{job.kind === "torrent" ? <Magnet size={18} /> : job.kind === "file" ? <File size={18} /> : null}</Thumb>
        <div className="min-w-0 flex-1">
          <h3 className="truncate" title={job.title}>{job.title}</h3>
          <p className={`truncate text-[13px] tabular-nums ${status === "done" ? "text-good" : failed ? "text-bad" : "text-soft"}`}>{facts.join(" · ")}</p>
          {active && job.itemTitle && <p className="truncate text-[13px] text-soft">{job.itemTitle}</p>}
        </div>
        {main && <button aria-label={main.label} title={main.label} className="icon-btn size-9" onClick={main.act}>{main.icon}</button>}
        <Menu id={job.id}>
          {status === "done" && job.kind === "video" && job.fileCount === 1 && <Item icon={<Play size={15} />} onClick={() => run(api.openFile(job.id))}>Play</Item>}
          {job.file && main?.label !== "Show in folder" && <Item icon={<FolderOpen size={15} />} onClick={() => run(api.showFile(job.id))}>Show in folder</Item>}
          <Item icon={<Copy size={15} />} onClick={() => void navigator.clipboard.writeText(job.url).then(() => say("Link copied"), say)}>Copy link</Item>
          {job.kind === "video" && <Item icon={<FileText size={15} />} onClick={() => setShowLog(!showLog)}>{showLog ? "Hide details" : "Show details"}</Item>}
          <Item icon={<Trash2 size={15} />} onClick={() => run(api.remove([job.id]))}>{active || status === "queued" ? "Cancel" : "Remove from list"}</Item>
        </Menu>
      </div>
      {(active || (status === "stopped" && p.percent !== null)) && (
        <div role="progressbar" aria-label={job.title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={p.percent === null ? undefined : Math.floor(p.percent)} className="mt-2.5 h-1 overflow-hidden rounded-full bg-well">
          {p.percent === null
            ? <div className="sweep h-full w-1/3 rounded-full bg-accent" />
            : <div className={`h-full rounded-full transition-[width] duration-200 ${active ? "bg-accent" : "bg-soft"}`} style={{ width: `${p.percent}%` }} />}
        </div>
      )}
      {job.problem && <div className="mt-2 pl-[90px]"><ProblemHelp problem={job.problem} onRetry={retry} compact={job.activity === job.problem.title} /></div>}
      {showLog && <Log id={job.id} live={active} />}
    </li>
  );
}

function Menu({ id, children }: { id: string; children: ReactNode }) {
  const [menu, anchor] = [`menu-${id}`, `--menu-${id}`];
  return (
    <>
      <button aria-label="More actions" title="More actions" popoverTarget={menu} className="icon-btn -ml-2 size-9" style={{ anchorName: anchor }}><Ellipsis size={18} /></button>
      <div id={menu} popover="auto" className="menu" style={{ positionAnchor: anchor }} onClick={(e) => e.currentTarget.hidePopover()}>{children}</div>
    </>
  );
}
function Item({ icon, onClick, children }: { icon: ReactNode; onClick: () => void; children: ReactNode }) {
  return <button onClick={onClick}><span className="text-soft">{icon}</span>{children}</button>;
}

function Log({ id, live }: { id: string; live: boolean }) {
  const [lines, setLines] = useState<string[]>([]);
  const box = useRef<HTMLPreElement>(null);
  useEffect(() => {
    const read = () => void api.log(id).then(setLines);
    read();
    if (!live) return;
    const timer = setInterval(read, 1000);
    return () => clearInterval(timer);
  }, [id, live]);
  useEffect(() => { box.current?.scrollTo(0, box.current.scrollHeight); }, [lines]);
  return <pre ref={box} className="mt-3 max-h-52 overflow-auto rounded-md bg-well p-2.5 font-mono text-xs break-all whitespace-pre-wrap select-text">{lines.join("\n") || "Nothing to show. Details are cleared when the app closes."}</pre>;
}
