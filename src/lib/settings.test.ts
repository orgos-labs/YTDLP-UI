import { expect, it } from "vitest";
import { applyPreset, changedOn, isChanged, optionTitle, PRESETS, searchSettings, setting, SETTINGS, shortHelp, usesPreset } from "./settings";
import { codecName, patternProblem, readLinks } from "./text";
import type { Settings } from "./types";

const defaults = {
  folder: "C:/d", maxParallel: 3, nightly: false, theme: "dark", notify: true, shareAfterDone: false, uploadLimit: "",
  options: {
    quality: "best", format: null, container: "auto", codec: "", audioOnly: false, audioFormat: "mp3", subtitles: false, subtitleLangs: "en.*",
    autoSubtitles: false, thumbnail: false, metadata: true, sponsorblock: "off", clipStart: "", clipEnd: "", browser: "", cookiesFile: "", username: "",
    rateLimit: "", onlyNew: false, wholePlaylist: false, playlistItems: "", isPlaylist: false, folder: "", filename: "", advanced: [],
  },
} satisfies Settings;

it("can change and reset every setting", () => {
  for (const s of SETTINGS) {
    const start = s.read(defaults);
    const other = s.control.type === "switch" ? !start : s.control.type === "select" ? s.control.choices.find(([v]) => v !== start)![0] : "x";
    const changed = s.write(defaults, other);
    expect(s.read(changed), s.id).toBe(other);
    expect(isChanged(s, changed, defaults), s.id).toBe(true);
    expect(s.write(changed, start), s.id).toEqual(defaults);
  }
});

it("gives every choice list the default it starts with", () => {
  for (const s of SETTINGS) if (s.control.type === "select") expect(s.control.choices.map(([v]) => v), s.id).toContain(s.read(defaults));
});

it("shares values with the advanced list and keeps the rest of it", () => {
  const old: Settings = { ...defaults, options: { ...defaults.options, advanced: [{ name: "--no-mtime", values: [] }, { name: "--proxy", values: ["http://a:1"] }, { name: "--geo-x", values: ["1"] }] } };
  expect(setting("proxy").read(old)).toBe("http://a:1");
  const next = setting("mtime").write(old, true);
  expect(next.options.advanced.map((o) => o.name)).toEqual(["--proxy", "--geo-x", "--mtime"]);
  expect(changedOn("network", old, defaults)).toBe(1);
  expect(changedOn("advanced", old, defaults)).toBe(3);
});

it("recognises each preset after applying it, and leaves the folder alone", () => {
  for (const p of PRESETS) {
    const s = applyPreset(p.values, { ...defaults, folder: "D:/mine" });
    expect(PRESETS.filter((q) => usesPreset(q.values, s)).map((q) => q.id)).toEqual([p.id]);
    expect(s.folder).toBe("D:/mine");
  }
});

it("finds settings by everyday and technical words", () => {
  const ids = (text: string) => searchSettings(text).map((s) => s.id);
  expect(ids("mp3")).toContain("audioFormat");
  expect(ids("thumbnail")).toContain("thumbnail");
  expect(ids("--proxy")).toEqual(["proxy"]);
  expect(ids("seeding")).toContain("share");
  expect(ids("  ")).toEqual([]);
});

it("has plain descriptions only for real options", async () => {
  const source = await import("./settings.ts?raw").then((m) => m.default as string);
  const help = await import("../../src-tauri/tests/fixtures/help.txt?raw").then((m) => m.default as string);
  const named = new Set(source.match(/"--[a-z0-9][a-z0-9-]*"/g)!.map((n) => n.slice(1, -1)).filter((n) => n !== "--no-"));
  expect([...named].filter((n) => !help.includes(`${n} `) && !help.includes(`${n}\n`) && !help.includes(`${n}\r`))).toEqual([]);
});

it("names raw options for people", () => {
  expect(optionTitle("--write-subs")).toBe("Write subtitles");
  expect(shortHelp("Number of retries (default is 10), or \"infinite\"")).toBe("Number of retries, or \"infinite\"");
  expect(shortHelp("Force IPv4. E.g. this. More")).toBe("Force IPv4");
});

it("checks file name patterns", () => {
  expect(patternProblem("%(title).180B [%(id)s].%(ext)s")).toBe("");
  for (const s of (setting("filename").control as unknown as { choices: [string, string][] }).choices) expect(patternProblem(s[0])).toBe("");
  expect(patternProblem("100% %(title)s.%(ext)s")).toContain("%%");
  expect(patternProblem("%(title.%(ext")).toContain("bracket");
  expect(patternProblem("%(title)s")).toContain("%(ext)s");
});

it("reads magnets, torrents and codec tags", () => {
  expect(readLinks("get magnet:?xt=urn:btih:abc&dn=x now")).toEqual(["magnet:?xt=urn:btih:abc&dn=x"]);
  expect(codecName("avc1.640028")).toBe("H.264");
  expect(codecName("vp8")).toBe("VP8");
});
