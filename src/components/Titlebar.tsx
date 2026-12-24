import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { type Page, useApp } from "../stores/app";

const PAGES: [Page, string][] = [
  ["download", "Download"],
  ["settings", "Settings"],
];

export default function Titlebar() {
  const { page, go } = useApp();
  const [maximized, setMaximized] = useState(false);
  const [asking, setAsking] = useState(false);

  useEffect(() => {
    const win = getCurrentWindow();
    const read = () => void win.isMaximized().then(setMaximized);
    read();
    const stops = [
      win.onResized(read),
      win.onCloseRequested((event) => {
        if (useApp.getState().jobs.some((j) => j.status === "running")) {
          event.preventDefault();
          setAsking(true);
        }
      }),
    ];
    return () => stops.forEach((s) => void s.then((stop) => stop()));
  }, []);

  const quit = async () => {
    await api.stop(useApp.getState().jobs.filter((j) => j.status === "running" || j.status === "queued").map((j) => j.id));
    await getCurrentWindow().destroy();
  };
  const control = "grid h-full w-[46px] place-items-center text-ink hover:bg-well";

  return (
    <header data-tauri-drag-region className="flex h-10 flex-none items-stretch border-b border-line bg-bg">
      <img src="/icon.svg" alt="" className="pointer-events-none mx-3 size-5 self-center" />
      <nav className="flex" aria-label="Pages">
        {PAGES.map(([id, label]) => (
          <button
            key={id}
            aria-current={page === id ? "page" : undefined}
            onClick={() => go(id)}
            className={`relative px-3 ${page === id ? "font-semibold text-ink after:absolute after:inset-x-3 after:-bottom-px after:h-0.5 after:bg-accent" : "text-soft hover:text-ink"}`}
          >
            {label}
          </button>
        ))}
      </nav>
      <div data-tauri-drag-region className="flex-1" />
      <button aria-label="Minimise" className={control} onClick={() => void getCurrentWindow().minimize()}><Minus size={16} strokeWidth={1.5} /></button>
      <button aria-label={maximized ? "Restore" : "Maximise"} className={control} onClick={() => void getCurrentWindow().toggleMaximize()}>
        {maximized ? <Copy size={13} strokeWidth={1.5} className="-scale-x-100" /> : <Square size={13} strokeWidth={1.5} />}
      </button>
      <button aria-label="Close" className={`${control} hover:bg-[#c42b1c] hover:text-white`} onClick={() => void getCurrentWindow().close()}><X size={17} strokeWidth={1.5} /></button>

      {asking && (
        <dialog ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setAsking(false)}
          className="m-auto w-96 rounded-xl border border-line bg-panel p-5 text-ink backdrop:bg-black/40">
          <h2 className="text-base font-semibold">Close while downloading?</h2>
          <p className="mt-1 text-soft">Your downloads will stop. Next time you open the app, press Resume to carry on.</p>
          <div className="mt-5 flex justify-end gap-2">
            <button className="btn" onClick={() => setAsking(false)}>Keep downloading</button>
            <button className="btn btn-main" onClick={() => void quit()}>Stop and close</button>
          </div>
        </dialog>
      )}
    </header>
  );
}
