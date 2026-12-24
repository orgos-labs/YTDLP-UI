import { open } from "@tauri-apps/plugin-dialog";
import { RotateCcw } from "lucide-react";
import { useId, useState } from "react";
import { isChanged, type Setting } from "../lib/settings";
import { patternProblem } from "../lib/text";
import type { Settings } from "../lib/types";
import { Toggle } from "./controls";

type Props = {
  setting: Setting;
  now: Settings;
  /** What "reset" goes back to. */
  base: Settings;
  onChange: (next: Settings) => void;
  resetLabel?: string;
};

/** One setting: its name, what it does, its control, and a way back when it was changed. */
export default function SettingRow({ setting: s, now, base, onChange, resetLabel = "Reset to default" }: Props) {
  const id = useId();
  const value = s.read(now);
  const changed = isChanged(s, now, base);
  const blocked = s.blocked?.(now) ?? "";
  const set = (v: string | boolean) => onChange(s.write(now, v));
  const help = blocked || s.help;
  const wide = s.control.type === "text" || s.control.type === "folder";

  return (
    <div className={`flex min-h-14 flex-wrap items-center gap-x-6 gap-y-2 py-3 ${blocked ? "text-soft" : ""}`}>
      <div className={wide ? "min-w-60 flex-1" : "min-w-52 flex-1"}>
        <div className="flex items-center gap-2">
          <label htmlFor={id}>{s.title}</label>
          {changed && (
            <span className="flex items-center gap-2 text-[13px]">
              <span className="text-accent">Changed</span>
              <button className="flex items-center gap-1 rounded text-soft hover:text-ink" title={resetLabel} aria-label={`${resetLabel}: ${s.title}`} onClick={() => set(s.read(base))}><RotateCcw size={12} />Reset</button>
            </span>
          )}
        </div>
        {help && <p id={`${id}h`} className="max-w-[52ch] text-[13px] text-soft">{help}</p>}
      </div>
      <Field id={id} setting={s} value={value} set={set} disabled={!!blocked} describedBy={help ? `${id}h` : undefined} />
    </div>
  );
}

function Field({ id, setting: s, value, set, disabled, describedBy }: { id: string; setting: Setting; value: string | boolean; set: (v: string | boolean) => void; disabled: boolean; describedBy?: string }) {
  const c = s.control;
  if (c.type === "switch") return <Toggle id={id} on={value === true} onChange={set} disabled={disabled} describedBy={describedBy} />;
  if (c.type === "select") return <Select id={id} control={c} value={String(value)} set={set} disabled={disabled} describedBy={describedBy} />;
  if (c.type === "text") {
    return <input id={id} className="field w-64 max-w-full" placeholder={c.placeholder} spellCheck={false} autoComplete="off" value={String(value)} disabled={disabled} aria-describedby={describedBy} onChange={(e) => set(e.target.value)} />;
  }
  const pick = async () => {
    const folder = await open({ directory: true, defaultPath: String(value) });
    if (folder) set(folder);
  };
  return (
    <div className="flex min-w-0 items-center gap-3">
      <span className="max-w-72 truncate text-soft select-text" title={String(value)}>{value}</span>
      <button id={id} className="btn" onClick={() => void pick()}>Change</button>
    </div>
  );
}

function Select({ id, control, value, set, disabled, describedBy }: { id: string; control: Extract<Setting["control"], { type: "select" }>; value: string; set: (v: string) => void; disabled: boolean; describedBy?: string }) {
  const known = control.choices.some(([v]) => v === value);
  const [writing, setWriting] = useState(false);
  const custom = control.custom && (writing || !known);
  const problem = custom && control.custom?.check === "pattern" ? patternProblem(value) : "";
  return (
    <div className="flex max-w-full flex-col items-end gap-2">
      <select id={id} className="field max-w-72" value={custom ? "custom" : value} disabled={disabled} aria-describedby={describedBy}
        onChange={(e) => {
          setWriting(e.target.value === "custom");
          if (e.target.value !== "custom") set(e.target.value);
        }}>
        {control.choices.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
        {control.custom && <option value="custom">{control.custom.label}…</option>}
        {!known && !control.custom && <option value={value}>{value}</option>}
      </select>
      {custom && <input aria-label={control.custom!.label} autoFocus={writing} className="field w-72 max-w-full" placeholder={control.custom!.placeholder} spellCheck={false} value={value} disabled={disabled} onChange={(e) => set(e.target.value)} />}
      {problem && <p className="max-w-72 text-right text-[13px] text-warn">{problem}</p>}
    </div>
  );
}
