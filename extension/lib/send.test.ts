import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, it, vi } from "vitest";
import { CHROME_ID, CHROME_KEY, FIREFOX_ID, HOST } from "./identity";
import { isLink, send } from "./send";

it("accepts web and magnet links only", () => {
  for (const url of ["https://a.com/ไทย?x=1#y", "http://127.0.0.1/a", "magnet:?xt=urn:btih:abc&dn=a%20b"]) expect(isLink(url)).toBe(true);
  for (const url of [undefined, "", "chrome://settings", "about:blank", "file:///C:/a.txt", "javascript:alert(1)", "blob:https://a.com/1", "a.com", `https://a.com/${"x".repeat(16_000)}`]) expect(isLink(url)).toBe(false);
});

it("sends the link and nothing else", async () => {
  const ask = vi.fn().mockResolvedValue({ ok: true });
  expect(await send("https://a.com/1", ask)).toBe("sent");
  expect(ask.mock.calls).toEqual([[HOST, { url: "https://a.com/1" }]]);
});

it("says when the app can't be reached", async () => {
  expect(await send("https://a.com", vi.fn().mockRejectedValue(new Error("Specified native messaging host not found.")))).toBe("not-connected");
  expect(await send("https://a.com", vi.fn().mockResolvedValue({ ok: false }))).toBe("not-connected");
  const ask = vi.fn();
  expect(await send("about:addons", ask)).toBe("not-a-link");
  expect(ask).not.toHaveBeenCalled();
});

it("has the ids the app expects", () => {
  const digest = createHash("sha256").update(Buffer.from(CHROME_KEY, "base64")).digest("hex").slice(0, 32);
  expect([...digest].map((d) => String.fromCharCode(97 + parseInt(d, 16))).join("")).toBe(CHROME_ID);
  const app = readFileSync("../src-tauri/src/browser.rs", "utf8");
  for (const id of [CHROME_ID, FIREFOX_ID, HOST]) expect(app).toContain(`"${id}"`);
});
