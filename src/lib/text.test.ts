import { describe, expect, it } from "vitest";
import { bytes, duration, isVideoInPlaylist, itemRanges, readLinks } from "./text";

describe("readLinks", () => {
  it("finds several links and drops repeats", () => {
    expect(readLinks("see https://a.com/1\nhttps://b.com/2 https://a.com/1")).toEqual(["https://a.com/1", "https://b.com/2"]);
  });
  it("adds https to bare addresses", () => {
    expect(readLinks("youtu.be/abc")).toEqual(["https://youtu.be/abc"]);
  });
  it("turns plain words into a search", () => {
    expect(readLinks("เพลง lofi")).toEqual(["ytsearch10:เพลง lofi"]);
    expect(readLinks("  ")).toEqual([]);
  });
});

it("compresses playlist picks", () => {
  expect(itemRanges([7, 1, 3, 2])).toBe("1:3,7");
  expect(itemRanges([])).toBe("");
});

it("spots a video opened from a playlist", () => {
  expect(isVideoInPlaylist("https://www.youtube.com/watch?v=a&list=b")).toBe(true);
  expect(isVideoInPlaylist("https://www.youtube.com/playlist?list=b")).toBe(false);
  expect(isVideoInPlaylist("https://notyoutube.com/watch?v=a&list=b")).toBe(false);
});

it("formats numbers", () => {
  expect(bytes(1_500_000)).toBe("1.5 MB");
  expect(duration(3725)).toBe("1:02:05");
});
