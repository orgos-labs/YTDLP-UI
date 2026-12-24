import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { X } from "lucide-react";
import { useEffect } from "react";
import DownloadPage from "./components/DownloadPage";
import SettingsPage from "./components/SettingsPage";
import Titlebar from "./components/Titlebar";
import { api } from "./lib/api";
import { start, useApp } from "./stores/app";
import { useLinks } from "./stores/links";

let started = false;

export default function App() {
  const { page, settings, notice, undo, say, go } = useApp();
  const theme = settings?.theme ?? "dark";

  useEffect(() => {
    if (started) return;
    started = true;
    void start();
    void getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type !== "drop") return;
      const torrents = payload.paths.filter((p) => /\.torrent$/i.test(p));
      if (!torrents.length) return say("Only .torrent files can be dropped here.");
      go("download");
      useLinks.getState().addLinks(torrents);
    });
  }, [say, go]);

  // Links from the browser extension. The first look finds the one that opened the app.
  const ready = settings !== null;
  useEffect(() => {
    if (!ready) return;
    const receive = async () => {
      const links = await api.takeLinks().catch(() => []);
      if (!links.length) return;
      go("download");
      useLinks.getState().addLinks(links);
    };
    const stop = listen("links-waiting", () => void receive());
    void stop.then(receive);
    return () => void stop.then((s) => s());
  }, [ready, go]);

  useEffect(() => {
    const system = matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      document.documentElement.dataset.theme = theme === "system" ? (system.matches ? "light" : "dark") : theme;
    };
    apply();
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [theme]);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => say(""), undo ? 10_000 : 7_000);
    return () => clearTimeout(timer);
  }, [notice, undo, say]);

  return (
    <div className="flex h-full flex-col">
      <Titlebar />
      <main className="min-h-0 flex-1">
        {settings && (
          <>
            {/* Kept mounted so typed text and scroll position survive a look at Settings. */}
            <div className="h-full" hidden={page !== "download"}><DownloadPage /></div>
            {page === "settings" && <SettingsPage />}
          </>
        )}
      </main>
      {notice && (
        <div role="status" className="fixed bottom-5 left-1/2 z-10 flex max-w-[85vw] -translate-x-1/2 items-center gap-3 rounded-lg bg-ink py-2 pr-2 pl-4 text-bg shadow-lg">
          <span className="select-text">{notice}</span>
          {undo && <button className="font-semibold underline underline-offset-2" onClick={() => { undo(); say(""); }}>Undo</button>}
          <button aria-label="Dismiss" className="rounded p-1 hover:opacity-70" onClick={() => say("")}><X size={16} /></button>
        </div>
      )}
    </div>
  );
}
