import { useApp } from "../stores/app";
import { TOOLS } from "./Updates";
import { bytes } from "../lib/text";

/** Shown until everything yt-dlp needs is on the computer. */
export default function SetupNotice() {
  const { tools, install, installing } = useApp();
  const absent = tools?.filter((t) => t.source === "missing") ?? [];
  if (!absent.length) return null;
  const missing = absent.filter((t) => !t.byHand).map((t) => t.tool);
  const size = missing.reduce((n, t) => n + TOOLS[t].megabytes, 0);
  const names = missing.map((t) => TOOLS[t].name).join(", ");
  return (
    <section className="rounded-lg bg-panel p-5">
      <h2 className="font-semibold">One step before you start</h2>
      {absent.filter((t) => t.byHand).map((t) => <p key={t.tool} className="mt-1 text-soft select-text">The app needs {TOOLS[t.tool].name}. {t.byHand} Then restart the app.</p>)}
      {missing.length > 0 && <><p className="mt-1 text-soft">
        The app needs {names}. They're free and come from their official GitHub releases, about {size} MB in total.
      </p>
      <button className="btn btn-main mt-3" disabled={!!installing} onClick={() => void install(missing)}>
        {installing ? `Installing ${TOOLS[installing.tool].name}… ${bytes(installing.done)}` : "Install"}
      </button></>}
    </section>
  );
}
