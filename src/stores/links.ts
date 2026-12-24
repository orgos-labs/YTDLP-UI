import { create } from "zustand";
import { api, toProblem } from "../lib/api";
import { hostOf, itemRanges, readLinks } from "../lib/text";
import type { JobOptions, NewJob, PickedFormat, Preview, Problem } from "../lib/types";
import { readyOptions, useApp } from "./app";

/** One pasted link and what was found there. */
export type Link = {
  id: string;
  url: string;
  wholePlaylist: boolean;
  preview: Preview | null;
  problem: Problem | null;
  /** Ticked playlist items or torrent files. */
  picked: Set<number>;
  format: PickedFormat | null;
};

type LinksState = {
  links: Link[];
  /** Choices for this download only. They sit on top of the saved settings and are dropped afterwards. */
  justNow: Partial<JobOptions>;
  add: (text: string) => void;
  addLinks: (urls: string[]) => void;
  check: (id: string, wholePlaylist?: boolean) => Promise<void>;
  drop: (id: string) => void;
  edit: (id: string, change: Partial<Link>) => void;
  setJustNow: (options: JobOptions) => void;
  /** Changes what is used every time, dropping any one-off choice for the same thing. */
  setAlways: (options: Partial<JobOptions>) => void;
  download: () => Promise<void>;
};

export const useLinks = create<LinksState>((set, get) => ({
  links: [],
  justNow: {},
  add: (text) => get().addLinks(readLinks(text)),
  addLinks: (urls) => {
    const known = new Set(get().links.map((l) => l.url));
    const fresh = urls
      .filter((url) => !known.has(url))
      .map((url): Link => ({ id: crypto.randomUUID(), url, wholePlaylist: false, preview: null, problem: null, picked: new Set(), format: null }));
    set((s) => ({ links: [...fresh, ...s.links] }));
    for (const link of fresh) void get().check(link.id);
  },
  check: async (id, wholePlaylist) => {
    const link = get().links.find((l) => l.id === id);
    if (!link) return;
    const whole = wholePlaylist ?? link.wholePlaylist;
    get().edit(id, { preview: null, problem: null, format: null, wholePlaylist: whole });
    try {
      const options = { ...useApp.getState().settings!.options, wholePlaylist: whole };
      const preview = await api.probe(id, link.url, options);
      get().edit(id, { preview, picked: new Set(preview.entries.map((e) => e.index)) });
    } catch (e) {
      get().edit(id, { problem: toProblem(e) });
    }
  },
  drop: (id) => {
    const link = get().links.find((l) => l.id === id);
    if (link) void api.cancelProbe(id, link.url);
    set((s) => ({ links: s.links.filter((l) => l.id !== id) }));
  },
  edit: (id, change) => set((s) => ({ links: s.links.map((l) => (l.id === id ? { ...l, ...change } : l)) })),
  setJustNow: (options) => set({ justNow: difference(useApp.getState().settings!.options, options) }),
  setAlways: (options) => {
    set((s) => ({ justNow: Object.fromEntries(Object.entries(s.justNow).filter(([key]) => !(key in options))) }));
    useApp.getState().set(options);
  },
  download: async () => {
    const app = useApp.getState();
    const ready = get().links.filter(isReady);
    const options = { ...app.settings!.options, ...get().justNow };
    try {
      await api.addJobs(ready.flatMap((l) => toJobs(l, options)));
      const added = new Set(ready.map((l) => l.id));
      set((s) => ({ links: s.links.filter((l) => !added.has(l.id)), justNow: {} }));
    } catch (e) {
      app.say(e);
    }
  },
}));

export function difference(base: JobOptions, now: JobOptions): Partial<JobOptions> {
  const same = (key: string) => JSON.stringify(base[key as keyof JobOptions]) === JSON.stringify(now[key as keyof JobOptions]);
  return Object.fromEntries(Object.entries(now).filter(([key]) => !same(key)));
}

export function isReady(link: Link): boolean {
  return link.preview !== null && (link.preview.entries.length === 0 ? !link.preview.isPlaylist : link.picked.size > 0);
}

export function toJobs(link: Link, base: JobOptions): NewJob[] {
  const p = link.preview!;
  const picked = p.entries.filter((e) => link.picked.has(e.index));
  const everything = picked.length === p.entries.length;
  const options: JobOptions = {
    ...readyOptions(base),
    format: link.format,
    wholePlaylist: link.wholePlaylist,
    isPlaylist: p.isPlaylist,
    playlistItems: "",
  };
  const job: NewJob = { kind: p.kind, files: null, url: link.url, title: p.title, thumbnail: p.thumbnail, site: p.site || hostOf(link.url), options };
  if (p.kind === "torrent" && !everything) return [{ ...job, files: picked.map((e) => e.index) }];
  if (!p.isPlaylist || everything) return [job];

  // A channel's tabs are lists themselves, and item numbers would apply inside each one.
  if (p.entries.some((e) => e.count !== null)) {
    return picked.filter((e) => e.url).map((e) => ({
      ...job,
      url: e.url!,
      title: e.title,
      thumbnail: e.thumbnail ?? p.thumbnail,
      options: { ...options, isPlaylist: e.count !== null },
    }));
  }
  return [{ ...job, options: { ...options, playlistItems: itemRanges([...link.picked]) } }];
}
