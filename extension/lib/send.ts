import { HOST } from "./identity";

/** The app checks this again. Longer than any real link, short enough to be safe. */
const LONGEST = 16_000;

export type Result = "sent" | "not-a-link" | "not-connected";

/** Web pages and magnet links. Browser pages such as settings, and files on this computer, are not links. */
export function isLink(url: string | undefined): url is string {
  if (!url || url.length > LONGEST) return false;
  try {
    return ["http:", "https:", "magnet:"].includes(new URL(url).protocol);
  } catch {
    return false;
  }
}

type Ask = (host: string, message: object) => Promise<unknown>;

/** Hands a link to the app. The browser starts the app's helper for each message and lets nobody else talk to it. */
export async function send(url: string | undefined, ask: Ask): Promise<Result> {
  if (!isLink(url)) return "not-a-link";
  try {
    const answer = (await ask(HOST, { url })) as { ok?: boolean } | undefined;
    return answer?.ok ? "sent" : "not-connected";
  } catch {
    return "not-connected";
  }
}
