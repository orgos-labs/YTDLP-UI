import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { open } from "@tauri-apps/plugin-dialog";
import { ClipboardPaste, Search } from "lucide-react";
import { useState } from "react";
import { readLinks } from "../lib/text";
import { useApp } from "../stores/app";
import { useLinks } from "../stores/links";

const isSearch = (text: string) => !!readLinks(text)[0]?.startsWith("ytsearch10:");

export default function UrlBar() {
  const [text, setText] = useState("");
  const { add, addLinks } = useLinks();
  const { say, go } = useApp();
  const canRun = useApp((s) => s.tools?.find((t) => t.tool === "ytdlp")?.source !== "missing");
  const submit = (value: string) => {
    add(value);
    setText("");
  };
  const paste = async () => {
    const copied = await readText().catch(() => "");
    if (!copied.trim()) return say("There's no link to paste. Copy one first.");
    if (isSearch(copied)) setText(copied.trim().slice(0, 200));
    else submit(copied);
  };
  const openTorrent = async () => {
    const files = await open({ multiple: true, filters: [{ name: "Torrent", extensions: ["torrent"] }] });
    if (files) addLinks(files);
  };

  return (
    <form onSubmit={(e) => { e.preventDefault(); submit(text); }}>
      <label htmlFor="links" className="sr-only">Link to download</label>
      <div className="flex items-start gap-2 rounded-xl border border-line bg-panel p-1.5 focus-within:border-accent">
        <textarea
          id="links"
          autoFocus
          rows={Math.min(5, text.split("\n").length)}
          value={text}
          spellCheck={false}
          disabled={!canRun}
          placeholder="Paste a link to a video, song, file or torrent"
          onChange={(e) => setText(e.target.value)}
          onPaste={(e) => {
            const pasted = e.clipboardData.getData("text");
            if (!text && pasted.trim() && !isSearch(pasted)) {
              e.preventDefault();
              submit(pasted);
            }
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              submit(text);
            }
          }}
          className="min-w-0 flex-1 resize-none bg-transparent px-3 py-2.5 text-base leading-6 outline-none select-text disabled:opacity-60"
        />
        {text.trim()
          ? <button className="btn h-11 border-transparent bg-well px-4"><Search size={16} />{isSearch(text) ? "Search YouTube" : "Find"}</button>
          : <button type="button" className="btn h-11 border-transparent bg-well px-4" disabled={!canRun} onClick={() => void paste()}><ClipboardPaste size={16} />Paste</button>}
      </div>
      <p className="mt-2 px-1 text-[13px] text-soft">
        Or type a few words to search YouTube, <button type="button" className="link" onClick={() => void openTorrent()}>open a torrent file</button>, or see <button type="button" className="link" onClick={() => go("settings", "sites")}>which sites work</button>.
      </p>
    </form>
  );
}
