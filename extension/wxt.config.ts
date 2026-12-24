import { defineConfig } from "wxt";
import { CHROME_KEY, FIREFOX_ID } from "./lib/identity";

export default defineConfig({
  outDir: "dist",
  manifest: ({ browser }) => ({
    name: "Send to yt-dlp UI",
    description: "Sends the page or link you choose to the yt-dlp UI app on this computer.",
    // Nothing here can read pages, cookies or history. The address is only visible at the moment you click.
    permissions: ["activeTab", "contextMenus", "nativeMessaging"],
    action: { default_title: "Send this page to yt-dlp UI" },
    ...(browser === "firefox"
      ? {
          browser_specific_settings: {
            gecko: {
              id: FIREFOX_ID,
              strict_min_version: "140.0",
              // The address you choose leaves the browser, so Firefox tells people about it when they install.
              data_collection_permissions: { required: ["browsingActivity"] },
            },
          },
        }
      : { key: CHROME_KEY }),
  }),
});
