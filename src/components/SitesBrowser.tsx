import { useMemo, useState } from "react";
import { useApp } from "../stores/app";
import { Title } from "./SettingsPage";

export default function SitesBrowser() {
  const { catalog, catalogError } = useApp();
  const [search, setSearch] = useState("");

  // "youtube:tab" and "youtube:search" are parts of one site, and so are "LinkedIn" and "linkedin".
  const sites = useMemo(() => {
    const groups = new Map<string, { name: string; parts: number; broken: number; words: string }>();
    for (const s of catalog?.sites ?? []) {
      const name = s.name.split(":")[0]!;
      const g = groups.get(name.toLowerCase()) ?? { name, parts: 0, broken: 0, words: "" };
      groups.set(name.toLowerCase(), { name: g.name, parts: g.parts + 1, broken: g.broken + Number(s.broken), words: `${g.words} ${s.name.toLowerCase()}` });
    }
    return [...groups.values()];
  }, [catalog]);
  const wanted = search.trim().toLowerCase().replace(/^https?:\/\/(www\.)?/, "").replace(/\.[a-z]{2,}(\/.*)?$/, "");
  const shown = sites.filter((s) => s.words.includes(wanted));

  return (
    <>
      <Title id="sites" help={`${catalog ? `Your version of yt-dlp knows ${sites.length.toLocaleString()} sites. ` : ""}Many others work too, so if yours isn't listed, paste the link and try it.`} />
      <input type="search" autoFocus aria-label="Search sites" placeholder="Search sites, or paste a link" className="field w-80 max-w-full" value={search} onChange={(e) => setSearch(e.target.value)} />
      <div className="mt-5">
        {!catalog && <p className={catalogError ? "text-bad" : "text-soft"}>{catalogError || "Loading sites…"}</p>}
        {catalog && !shown.length && <p className="text-soft">Not in the list. Paste the link on the Download page to find out if it works.</p>}
        <ul className="columns-[180px] gap-6">
          {shown.map((s) => (
            <li key={s.name} className="truncate py-0.5 select-text" title={s.name}>
              {s.name}
              {s.broken === s.parts ? <span className="text-bad"> (not working)</span> : s.broken > 0 && <span className="text-warn"> (partly working)</span>}
            </li>
          ))}
        </ul>
      </div>
    </>
  );
}
