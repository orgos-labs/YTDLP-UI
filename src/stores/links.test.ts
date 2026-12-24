import { expect, it } from "vitest";
import type { Entry, JobOptions, Preview } from "../lib/types";
import { difference, isReady, type Link, toJobs } from "./links";

const entry = (index: number, count: number | null = null): Entry => ({ index, title: `e${index}`, url: `https://v/${index}`, duration: null, thumbnail: null, count, size: null });
const link = (entries: Entry[], picked: number[]): Link => ({
  id: "1", url: "https://v/list", wholePlaylist: false, problem: null, format: null, picked: new Set(picked),
  preview: { kind: "video", isPlaylist: true, title: "List", site: "v", thumbnail: null, entries } as unknown as Preview,
});
const base = { advanced: [{ name: "--retries", values: [""] }, { name: "--no-mtime", values: [] }] } as unknown as JobOptions;

it("sends the whole list without numbers, so items past the preview are included", () => {
  const [job] = toJobs(link([entry(1), entry(2)], [1, 2]), base);
  expect(job!.options.playlistItems).toBe("");
});
it("sends numbers for part of a list", () => {
  const [job] = toJobs(link([entry(1), entry(2), entry(3)], [1, 3]), base);
  expect(job!.options.playlistItems).toBe("1,3");
});
it("queues chosen channel tabs separately", () => {
  const jobs = toJobs(link([entry(1, 5), entry(2, 9)], [2]), base);
  expect(jobs.map((j) => [j.url, j.options.isPlaylist, j.options.playlistItems])).toEqual([["https://v/2", true, ""]]);
});
it("leaves out half-filled advanced options", () => {
  const [job] = toJobs(link([entry(1)], [1]), base);
  expect(job!.options.advanced.map((o) => o.name)).toEqual(["--no-mtime"]);
});
it("sends the chosen files of a torrent", () => {
  const torrent = link([entry(0), entry(1)], [1]);
  torrent.preview = { ...torrent.preview!, kind: "torrent", isPlaylist: false };
  expect(toJobs(torrent, base).map((j) => [j.kind, j.files])).toEqual([["torrent", [1]]]);
  torrent.picked = new Set([0, 1]);
  expect(toJobs(torrent, base)[0]!.files).toBeNull();
  torrent.picked = new Set();
  expect(isReady(torrent)).toBe(false);
});
it("keeps only what differs for a one-off choice", () => {
  const saved = { quality: "best", advanced: [] } as unknown as JobOptions;
  expect(difference(saved, { ...saved, quality: "720" })).toEqual({ quality: "720" });
  expect(difference(saved, { ...saved, advanced: [] })).toEqual({});
});
