import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api, toProblem } from "../lib/api";
import { useApp } from "../stores/app";
import { More } from "./controls";

const BROWSERS = ["firefox", "chrome", "edge", "brave", "opera", "vivaldi", "chromium", "whale"];

export default function LoginFields() {
  const o = useApp((s) => s.settings!.options);
  const set = useApp((s) => s.set);
  const [pasting, setPasting] = useState(false);
  const pickFile = async () => {
    const file = await open({ filters: [{ name: "Cookies", extensions: ["txt"] }] });
    if (file) set({ cookiesFile: file });
  };
  return (
    <div>
      <div className="flex flex-wrap items-center gap-x-6 gap-y-2 py-2">
        <label htmlFor="browser" className="min-w-52 flex-1">Browser you're signed in with
          <span className="block text-[13px] text-soft">Firefox works best. Chrome and Edge often block this on Windows. Heavy use can get an account banned.</span>
        </label>
        <select id="browser" className="field" value={o.browser} onChange={(e) => set({ browser: e.target.value })}>
          <option value="">Don't sign in</option>
          {BROWSERS.map((b) => <option key={b} value={b}>{b[0]!.toUpperCase() + b.slice(1)}</option>)}
        </select>
      </div>
      <More title="Other ways to sign in" open={!!(o.cookiesFile || o.username)}>
        <div className="divide-y divide-line border-t border-line">
          <div className="py-3">
            <p>Cookies</p>
            <p className="text-[13px] text-soft">Saved by a browser add-on such as "Get cookies.txt LOCALLY". Treat them like a password.</p>
            {o.cookiesFile ? (
              <p className="mt-2 flex items-center gap-3">
                <span className="max-w-72 truncate" title={o.cookiesFile}>Using {o.cookiesFile.split(/[\\/]/).pop()}</span>
                <button className="link" onClick={() => set({ cookiesFile: "" })}>Stop using it</button>
              </p>
            ) : pasting ? <PasteCookies done={() => setPasting(false)} /> : (
              <div className="mt-2 flex gap-2">
                <button className="btn" onClick={() => void pickFile()}>Choose a file</button>
                <button className="btn" onClick={() => setPasting(true)}>Paste cookies</button>
              </div>
            )}
          </div>
          <div className="py-3">
            <p>Username and password</p>
            <p className="text-[13px] text-soft">Works on some sites, but not YouTube. Your password is forgotten when you close the app.</p>
            <div className="mt-2 flex flex-wrap gap-2">
              <input aria-label="Username" className="field" placeholder="Username" autoComplete="off" value={o.username} onChange={(e) => set({ username: e.target.value })} />
              <input aria-label="Password" className="field" placeholder="Password" type="password" autoComplete="off" value={o.password ?? ""} onChange={(e) => set({ password: e.target.value })} />
            </div>
          </div>
        </div>
      </More>
    </div>
  );
}

function PasteCookies({ done }: { done: () => void }) {
  const set = useApp((s) => s.set);
  const [text, setText] = useState("");
  const [problem, setProblem] = useState("");
  const save = async () => {
    try {
      set({ cookiesFile: await api.saveCookies(text) });
      done();
    } catch (e) {
      setProblem(toProblem(e).title);
    }
  };
  return (
    <div className="mt-2">
      <textarea aria-label="Cookies" autoFocus rows={4} spellCheck={false} className="field h-auto w-full resize-y py-2 font-mono text-xs" value={text} onChange={(e) => setText(e.target.value)} />
      {problem && <p role="alert" className="text-[13px] text-bad">{problem}</p>}
      <div className="mt-2 flex gap-2">
        <button className="btn" disabled={!text.trim()} onClick={() => void save()}>Use these cookies</button>
        <button className="btn" onClick={done}>Cancel</button>
      </div>
    </div>
  );
}
