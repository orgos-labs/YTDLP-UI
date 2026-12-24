import { Search } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { applyPreset, changedOn, optionTitle, PAGES, type PageId, PRESETS, searchSettings, SETTINGS, type Setting, usesPreset } from "../lib/settings";
import { useApp } from "../stores/app";
import About from "./About";
import BrowserExtension from "./BrowserExtension";
import AdvancedOptions, { matchOptions, OptionRow } from "./AdvancedOptions";
import { More } from "./controls";
import LoginFields from "./LoginFields";
import SettingRow from "./SettingRow";
import SitesBrowser from "./SitesBrowser";
import Updates from "./Updates";

export default function SettingsPage() {
  const { section, go, settings, defaults } = useApp();
  const [search, setSearch] = useState("");
  const body = useRef<HTMLDivElement>(null);
  const open = (id: PageId) => {
    setSearch("");
    go("settings", id);
  };
  useEffect(() => { body.current?.scrollTo(0, 0); }, [section, search]);

  return (
    <div className="grid h-full grid-cols-[220px_minmax(0,1fr)] max-[720px]:grid-cols-1 max-[720px]:grid-rows-[auto_minmax(0,1fr)]">
      <div className="overflow-y-auto px-3 py-5 max-[720px]:border-b max-[720px]:border-line max-[720px]:py-3">
        <label className="relative block">
          <Search size={15} className="pointer-events-none absolute top-2.5 left-2.5 text-soft" />
          <input type="search" aria-label="Search settings" placeholder="Search settings" className="field w-full pl-8" value={search} onChange={(e) => setSearch(e.target.value)} />
        </label>
        <nav aria-label="Settings" className="mt-3 max-[720px]:hidden">
          {PAGES.filter((p) => !p.hidden).map((p) => {
            const current = !search && section === p.id;
            const changed = changedOn(p.id, settings!, defaults!);
            return (
              <button key={p.id} aria-current={current || undefined} onClick={() => open(p.id)}
                className={`flex h-9 w-full items-center rounded-md px-3 text-left ${p.id === "updates" || p.id === "advanced" ? "mt-3" : ""} ${current ? "bg-well font-semibold" : "text-soft hover:text-ink"}`}>
                <span className="flex-1">{p.label}</span>
                {changed > 0 && <span className="text-[13px] font-normal text-accent" title={`${changed} changed`}>{changed}</span>}
              </button>
            );
          })}
        </nav>
        <select aria-label="Settings page" className="field mt-2 w-full min-[721px]:hidden" value={section} onChange={(e) => open(e.target.value as PageId)}>
          {PAGES.map((p) => <option key={p.id} value={p.id}>{p.label}</option>)}
        </select>
      </div>
      <div ref={body} className="min-h-0 overflow-y-auto px-8 py-6 [scrollbar-gutter:stable] max-[720px]:px-5">
        <div className="mx-auto max-w-[640px]">
          {search.trim() ? <Results text={search} open={open} /> : <Page id={section} />}
        </div>
      </div>
    </div>
  );
}

function Page({ id }: { id: PageId }) {
  if (id === "general") return <General />;
  if (id === "signin") return <SignIn />;
  if (id === "browser") return <BrowserExtension />;
  if (id === "updates") return <Updates />;
  if (id === "advanced") return <AdvancedOptions />;
  if (id === "sites") return <SitesBrowser />;
  if (id === "about") return <About />;
  return <><Title id={id} /><Rows settings={SETTINGS.filter((s) => s.page === id)} /></>;
}

export function Title({ id, help }: { id: PageId; help?: string }) {
  return (
    <header className="mb-4">
      <h1 className="text-xl font-semibold">{PAGES.find((p) => p.id === id)!.label}</h1>
      {help && <p className="mt-1 max-w-[60ch] text-soft">{help}</p>}
    </header>
  );
}

/** A page's everyday settings in their groups, with the rarely needed ones behind "More". */
function Rows({ settings }: { settings: Setting[] }) {
  const { settings: now, defaults, change } = useApp();
  const row = (s: Setting) => <SettingRow key={s.id} setting={s} now={now!} base={defaults!} onChange={change} />;
  const main = settings.filter((s) => !s.extra);
  const extra = settings.filter((s) => s.extra);
  const groups = [...new Set(main.map((s) => s.group))];
  const changed = extra.filter((s) => s.read(now!) !== s.read(defaults!)).length;
  return (
    <>
      {groups.map((g) => (
        <section key={g} aria-label={g || undefined} className="mb-6">
          {groups.length > 1 && g && <h2 className="border-b border-line pb-1.5 text-[13px] font-semibold text-soft">{g}</h2>}
          <div className="divide-y divide-line">{main.filter((s) => s.group === g).map(row)}</div>
        </section>
      ))}
      {extra.length > 0 && <More title="More" note={changed ? `${changed} changed` : undefined} open={changed > 0}><div className="divide-y divide-line border-t border-line">{extra.map(row)}</div></More>}
    </>
  );
}

function General() {
  const { settings, defaults, change, say } = useApp();
  const now = settings!;
  // Undo puts back everything as it was, whatever the button changed.
  const apply = (next: typeof now, message: string) => {
    change(next);
    say(message, () => useApp.getState().change(now));
  };
  return (
    <>
      <Title id="general" />
      <section aria-labelledby="presets" className="mb-8">
        <h2 id="presets" className="font-semibold">Quick setup</h2>
        <p className="text-soft">Pick what you mostly do. You can still change anything afterwards.</p>
        <div className="mt-3 divide-y divide-line rounded-xl bg-panel px-1">
          {PRESETS.map((p) => {
            const used = usesPreset(p.values, now);
            return (
              <label key={p.id} className="flex items-center gap-3 px-4 py-2.5">
                <input type="radio" name="preset" className="size-4 accent-accent" checked={used} onChange={() => apply(applyPreset(p.values, now), `Set up for: ${p.title}`)} />
                <span className="w-32 flex-none">{p.title}</span>
                <span className="text-[13px] text-soft">{p.help}</span>
              </label>
            );
          })}
        </div>
      </section>
      <Rows settings={SETTINGS.filter((s) => s.page === "general")} />
      <div className="flex items-center gap-6 border-t border-line py-4">
        <p className="flex-1">Start over<span className="block text-[13px] text-soft">Puts every setting back to how it was when you installed the app, except your folder</span></p>
        <button className="btn" onClick={() => apply({ ...defaults!, folder: now.folder }, "All settings were reset")}>Reset all settings</button>
      </div>
    </>
  );
}

function SignIn() {
  return (
    <>
      <Title id="signin" help="Only needed for private, members-only or age-restricted videos. The app uses the browser where you're already signed in." />
      <LoginFields />
    </>
  );
}

function Results({ text, open }: { text: string; open: (id: PageId) => void }) {
  const { settings: now, defaults, change, catalog } = useApp();
  const found = searchSettings(text);
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const pages = PAGES.filter((p) => words.every((w) => `${p.label} ${p.words}`.toLowerCase().includes(w)));
  const covered = useMemo(() => new Set(found.map((s) => s.flag)), [found]);
  const options = matchOptions(catalog?.options ?? [], text).filter((o) => !covered.has(o.name) && !covered.has(o.opposite ?? "")).slice(0, 40);

  if (!found.length && !options.length && !pages.length) return <p className="text-soft">Nothing found for "{text}". Try another word.</p>;
  return (
    <>
      {pages.length > 0 && <p className="mb-4 text-soft">Go to {pages.map((p, i) => <span key={p.id}>{i > 0 && ", "}<button className="link" onClick={() => open(p.id)}>{p.label}</button></span>)}</p>}
      {found.length > 0 && <div className="mb-6 divide-y divide-line">{found.map((s) => <SettingRow key={s.id} setting={s} now={now!} base={defaults!} onChange={change} />)}</div>}
      {options.length > 0 && (
        <section aria-label="Advanced options">
          <h2 className="border-b border-line pb-1.5 text-[13px] font-semibold text-soft">Advanced options</h2>
          <ul className="divide-y divide-line">{options.map((o) => <OptionRow key={o.name} def={o} title={optionTitle(o.name)} />)}</ul>
        </section>
      )}
    </>
  );
}
