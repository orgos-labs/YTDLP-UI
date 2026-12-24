import { ChevronRight, Copy, Plus, RotateCcw, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, toProblem } from "../lib/api";
import { GROUP_NAMES, optionTitle, plainHelp, SETTINGS } from "../lib/settings";
import type { AdvancedOption, OptionDef } from "../lib/types";
import { readyOptions, useApp } from "../stores/app";
import { useLinks } from "../stores/links";
import { More } from "./controls";
import { Title } from "./SettingsPage";

const SECRET = ["--password", "--video-password", "--ap-password", "--twofactor", "--client-certificate-password"];
const WITHOUT_LINK = ["--list-extractors", "--extractor-descriptions", "--list-impersonate-targets", "--ap-list-mso", "--rm-cache-dir"];
const LOOKUPS = "Look something up";
const MANAGED = "Taken care of by the app";

/** "--no-x" is shown as the Off choice of "--x", but can still be found by its own name. */
const rowsOf = (options: OptionDef[]) => options.filter((o) => !(o.name.startsWith("--no-") && o.opposite));

export function matchOptions(options: OptionDef[], text: string): OptionDef[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const inName = (o: OptionDef) => words.every((w) => `${o.name} ${optionTitle(o.name)}`.toLowerCase().includes(w));
  return rowsOf(options)
    .filter((o) => words.every((w) => `${o.name} ${o.short ?? ""} ${o.opposite ?? ""} ${optionTitle(o.name)} ${plainHelp(o)} ${o.help}`.toLowerCase().includes(w)))
    .sort((a, b) => Number(inName(b)) - Number(inName(a)));
}

export default function AdvancedOptions() {
  const { catalog, catalogError, settings, set, say } = useApp();
  const used = settings!.options.advanced;
  const rows = useMemo(() => rowsOf(catalog?.options ?? []), [catalog]);
  const isUsed = (o: OptionDef) => used.some((u) => u.name === o.name || u.name === o.opposite);
  const groupOf = (o: OptionDef) => (o.kind === "lookup" ? LOOKUPS : o.kind === "managed" ? MANAGED : (GROUP_NAMES[o.section] ?? o.section));
  const groups = [...new Set(rows.filter((o) => o.kind === "setting").map(groupOf)), LOOKUPS, MANAGED];
  const changed = rows.filter(isUsed);
  const reset = () => {
    set({ advanced: [] });
    say("Advanced options were reset", () => useApp.getState().set({ advanced: used }));
  };

  return (
    <>
      <Title id="advanced" help="Most people never need these. They're for when you know exactly which yt-dlp option you want. Use the search on the left to find one." />
      {!catalog && <p className={catalogError ? "text-bad" : "text-soft"}>{catalogError || "Loading options…"}</p>}
      {changed.length > 0 && (
        <section aria-label="Changed options" className="mb-6">
          <div className="flex items-center border-b border-line pb-1.5">
            <h2 className="flex-1 text-[13px] font-semibold text-soft">Changed by you</h2>
            <button className="text-[13px] text-soft hover:text-ink" onClick={reset}>Reset these</button>
          </div>
          <ul className="divide-y divide-line">{changed.map((o) => <OptionRow key={o.name} def={o} title={optionTitle(o.name)} />)}</ul>
        </section>
      )}
      {catalog && (
        <div className="divide-y divide-line border-y border-line">
          {groups.map((g) => {
            const mine = rows.filter((o) => groupOf(o) === g);
            return mine.length > 0 && <More key={g} title={g} note={mine.length}><ul className="mb-3 divide-y divide-line pl-6">{mine.map((o) => <OptionRow key={o.name} def={o} title={optionTitle(o.name)} />)}</ul></More>;
          })}
        </div>
      )}
      <Command />
    </>
  );
}

type Mode = "default" | "on" | "off";

export function OptionRow({ def, title }: { def: OptionDef; title: string }) {
  const { settings, set } = useApp();
  const all = settings!.options.advanced;
  const mine = all.filter((o) => o.name === def.name);
  const mode: Mode = mine.length ? "on" : def.opposite && all.some((o) => o.name === def.opposite) ? "off" : "default";
  const empty = (): AdvancedOption => ({ name: def.name, values: def.values.map(() => "") });
  const everyday = SETTINGS.find((s) => s.flag === def.name || (def.opposite && s.flag === def.opposite));

  const save = (next: AdvancedOption[]) => set({ advanced: [...all.filter((o) => o.name !== def.name && o.name !== def.opposite), ...next] });
  const setMode = (m: Mode) => save(m === "on" ? [empty()] : m === "off" ? [{ name: def.opposite!, values: [] }] : []);
  const edit = (row: number, col: number, value: string) =>
    save(mine.map((o, i) => (i === row ? { ...o, values: def.values.map((_, j) => (j === col ? value : (o.values[j] ?? ""))) } : o)));
  const state = mode === "off" ? "Off" : mode === "default" ? "" : SECRET.includes(def.name) || !def.values.length ? "On" : mine.map((o) => o.values.join(" ")).join(", ") || "Not filled in";

  return (
    <li>
      <details>
        <summary className="flex items-center gap-2 py-2.5">
          <ChevronRight size={14} className="chevron flex-none text-soft" />
          <span className="min-w-0 flex-1">
            <span className="block">{title}</span>
            <span className="block truncate text-[13px] text-soft">{plainHelp(def)}</span>
          </span>
          {state && <span className="max-w-40 flex-none truncate text-[13px] text-accent">{state}</span>}
        </summary>
        <div className="space-y-3 pb-4 pl-6">
          {def.help !== plainHelp(def) && <p className="max-w-[62ch] text-[13px] text-soft select-text">{def.help}</p>}
          <p className="font-mono text-xs text-soft select-text">{[def.name, ...def.values].join(" ")}{def.short && `   ${def.short}`}{def.opposite && `   ${def.opposite}`}</p>
          {def.warning && <p className="max-w-[62ch] text-[13px] text-warn">{def.warning}</p>}
          {everyday && <p className="text-[13px] text-soft">The same as "{everyday.title}" in your everyday settings.</p>}
          {def.kind === "managed" && <p className="text-[13px]">{def.note}</p>}
          {def.kind === "lookup" && <Lookup def={def} />}
          {def.kind === "setting" && (
            <div className="flex items-center gap-3">
              <select aria-label={title} className="field" value={mode} onChange={(e) => setMode(e.target.value as Mode)}>
                <option value="default">Default</option>
                <option value="on">{def.values.length ? "Set a value" : "On"}</option>
                {def.opposite && <option value="off">Off</option>}
              </select>
              {mode !== "default" && <button className="flex items-center gap-1 text-[13px] text-accent hover:underline" onClick={() => setMode("default")}><RotateCcw size={12} />Reset</button>}
            </div>
          )}
          {mode === "on" && def.values.length > 0 && (
            <div className="space-y-2">
              {mine.map((o, row) => (
                <div key={row} className="flex max-w-lg items-center gap-2">
                  {def.values.map((label, col) => (
                    <input key={label} aria-label={`${title}: ${label}`} placeholder={label} spellCheck={false} autoComplete="off"
                      type={SECRET.includes(def.name) ? "password" : "text"} list={def.choices.length ? `choices${def.name}` : undefined}
                      className="field min-w-0 flex-1" value={o.values[col] ?? ""} onChange={(e) => edit(row, col, e.target.value)} />
                  ))}
                  {mine.length > 1 && <button aria-label="Remove this value" className="icon-btn" onClick={() => save(mine.filter((_, i) => i !== row))}><X size={15} /></button>}
                </div>
              ))}
              {def.choices.length > 0 && <datalist id={`choices${def.name}`}>{def.choices.map((c) => <option key={c} value={c} />)}</datalist>}
              {def.repeatable && <button className="btn" onClick={() => save([...mine, empty()])}><Plus size={14} />Add another</button>}
              {mine.some((o) => o.values.some((v) => !v)) && <p className="text-[13px] text-soft">Not used until it's filled in.</p>}
            </div>
          )}
        </div>
      </details>
    </li>
  );
}

/** Options that print information instead of downloading. */
function Lookup({ def }: { def: OptionDef }) {
  const options = useApp((s) => s.settings!.options);
  const firstLink = useLinks((s) => s.links[0]?.url ?? "");
  const [url, setUrl] = useState(firstLink);
  const [busy, setBusy] = useState(false);
  const [output, setOutput] = useState("");
  const needsUrl = !WITHOUT_LINK.includes(def.name);
  const run = async () => {
    setBusy(true);
    setOutput(await api.runLookup(def.name, url, options).catch((e) => toProblem(e).title));
    setBusy(false);
  };
  return (
    <>
      <form className="flex max-w-lg gap-2" onSubmit={(e) => { e.preventDefault(); void run(); }}>
        {needsUrl && <input aria-label="Link" placeholder="Link" className="field min-w-0 flex-1" value={url} onChange={(e) => setUrl(e.target.value)} />}
        <button className="btn" disabled={busy || (needsUrl && !url.trim())}>{busy ? "Working…" : "Show"}</button>
      </form>
      {output && <pre className="max-h-80 overflow-auto rounded-md bg-well p-3 font-mono text-xs select-text">{output}</pre>}
    </>
  );
}

function Command() {
  const { settings, say } = useApp();
  const url = useLinks((s) => s.links[0]?.url ?? "");
  const [result, setResult] = useState({ text: "", ok: true });
  useEffect(() => {
    let current = true;
    api.previewCommand(url, readyOptions(settings!.options)).then(
      (text) => { if (current) setResult({ text, ok: true }); },
      (e) => { if (current) setResult({ text: toProblem(e).title, ok: false }); },
    );
    return () => { current = false; };
  }, [url, settings]);
  return (
    <More title="The command your settings make">
      <div className="flex items-start gap-2 rounded-md bg-well p-3">
        <code className={`min-w-0 flex-1 text-xs break-words select-text ${result.ok ? "" : "text-bad"}`}>{result.text}</code>
        {result.ok && <button aria-label="Copy command" className="icon-btn -m-1" onClick={() => void navigator.clipboard.writeText(result.text).then(() => say("Command copied"), say)}><Copy size={15} /></button>}
      </div>
    </More>
  );
}
