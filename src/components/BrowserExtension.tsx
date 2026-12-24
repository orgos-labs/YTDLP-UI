import { type ReactNode, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { ExtensionStatus } from "../lib/types";
import { useApp } from "../stores/app";
import { Segments } from "./controls";
import { Title } from "./SettingsPage";

type Browser = "chrome" | "firefox";

export default function BrowserExtension() {
  const say = useApp((s) => s.say);
  const [status, setStatus] = useState<ExtensionStatus | null>(null);
  const [browser, setBrowser] = useState<Browser>("chrome");
  const refresh = () => api.extensionStatus().then(setStatus, say);
  useEffect(() => { void refresh(); }, []);

  const connect = async (on: boolean) => {
    try {
      await api.connectBrowsers(on);
      say(on ? "Your browsers can send links now" : "Browsers can no longer send links");
    } catch (e) {
      say(e);
    }
    await refresh();
  };

  return (
    <>
      <Title id="browser" help="Adds a button to your browser that sends the page you're on to this app. You can also right-click any link. It only sees an address when you click, and nothing downloads until you say so." />
      {status && (
        <ol className="divide-y divide-line border-y border-line">
          <Step number={1} title="Let browsers send links to this app">
            {status.connected
              ? <p className="flex flex-wrap items-center gap-3"><span className="text-good">Connected</span><button className="link" onClick={() => void connect(false)}>Disconnect</button></p>
              : <button className="btn btn-main" onClick={() => void connect(true)}>Connect</button>}
          </Step>
          <Step number={2} title="Add the extension to your browser">
            {status.chrome && status.firefox ? (
              <>
                <div className="flex"><Segments label="Browser" value={browser} options={[["chrome", "Chrome, Edge, Brave"], ["firefox", "Firefox"]]} onChange={setBrowser} /></div>
                {browser === "chrome" ? (
                  <ul className="mt-4 list-disc space-y-1.5 pl-5">
                    <li>In your browser, open <Address>chrome://extensions</Address></li>
                    <li>Turn on <strong>Developer mode</strong>.</li>
                    <li>Press <strong>Load unpacked</strong>, paste this location and press <strong>Select Folder</strong>. <Copy text={status.chrome} label="Copy location" /></li>
                    <li>Click the puzzle icon by the address bar and pin <strong>Send to yt-dlp UI</strong>.</li>
                  </ul>
                ) : (
                  <>
                    <ul className="mt-4 list-disc space-y-1.5 pl-5">
                      <li>In Firefox, open <Address>about:debugging#/runtime/this-firefox</Address></li>
                      <li>Press <strong>Load Temporary Add-on</strong>.</li>
                      <li>Paste this location and press <strong>Open</strong>. <Copy text={status.firefox} label="Copy location" /></li>
                    </ul>
                    <p className="mt-3 text-[13px] text-warn">Firefox removes it when you close the browser. To keep it, Mozilla has to sign it first. The README explains how.</p>
                  </>
                )}
              </>
            ) : <p className="text-soft">This copy of the app came without the extension. Install the app again to get it.</p>}
          </Step>
        </ol>
      )}
    </>
  );
}

function Step({ number, title, children }: { number: number; title: string; children: ReactNode }) {
  return (
    <li className="flex gap-4 py-5">
      <span aria-hidden className="grid size-6 flex-none place-items-center rounded-full bg-well text-[13px] tabular-nums">{number}</span>
      <div className="min-w-0 flex-1">
        <h2 className="mb-3 font-semibold">{title}</h2>
        {children}
      </div>
    </li>
  );
}

/** Browsers don't let other programs open these pages, so they are copied instead. */
function Address({ children }: { children: string }) {
  return <><code className="text-[13px] select-text">{children}</code> <Copy text={children} label="Copy" /></>;
}

function Copy({ text, label }: { text: string; label: string }) {
  const say = useApp((s) => s.say);
  return <button className="link text-[13px]" title={text} onClick={() => void navigator.clipboard.writeText(text).then(() => say("Copied"), say)}>{label}</button>;
}
