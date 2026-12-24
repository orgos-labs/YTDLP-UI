import { send } from "../lib/send";

const PAGE = "send-page";
const LINK = "send-link";

export default defineBackground(() => {
  browser.runtime.onInstalled.addListener(async () => {
    await browser.contextMenus.removeAll();
    // On a video the browser offers no page menu, so those need naming too.
    browser.contextMenus.create({ id: PAGE, title: "Send this page to yt-dlp UI", contexts: ["page", "video", "audio"] });
    browser.contextMenus.create({ id: LINK, title: "Send this link to yt-dlp UI", contexts: ["link"] });
  });

  browser.action.onClicked.addListener((tab) => void deliver(tab.url, tab.id));
  browser.contextMenus.onClicked.addListener((info, tab) =>
    void deliver(info.menuItemId === LINK ? info.linkUrl : (info.pageUrl ?? tab?.url), tab?.id),
  );
});

async function deliver(url: string | undefined, tabId: number | undefined) {
  const result = await send(url, (host, message) => browser.runtime.sendNativeMessage(host, message));
  if (result === "sent") return mark("✓", "#2b7044", "Sent to yt-dlp UI", tabId);
  if (result === "not-a-link") return mark("!", "#ad2a20", "There's nothing to send from this page", tabId);
  await browser.tabs.create({ url: `${browser.runtime.getURL("/connect.html")}#${encodeURIComponent(url!)}` });
}

/** Shows a small sign on the button for a moment. */
async function mark(text: string, color: string, title: string, tabId: number | undefined) {
  const { action } = browser;
  await Promise.all([action.setBadgeText({ text, tabId }), action.setBadgeBackgroundColor({ color, tabId }), action.setBadgeTextColor({ color: "#fff", tabId }), action.setTitle({ title, tabId })]);
  setTimeout(() => {
    // The tab may be closed by now, which is fine.
    void Promise.all([action.setBadgeText({ text: "", tabId }), action.setTitle({ title: "Send this page to yt-dlp UI", tabId })]).catch(() => {});
  }, 2500);
}
