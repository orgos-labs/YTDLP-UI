import { ChevronRight } from "lucide-react";
import type { Problem } from "../lib/types";
import { useApp } from "../stores/app";
import LoginFields from "./LoginFields";

/** Explains a failure and offers the thing that usually fixes it. */
export default function ProblemHelp({ problem, onRetry, compact }: { problem: Problem; onRetry: () => void; compact?: boolean }) {
  const go = useApp((s) => s.go);
  return (
    <div className="space-y-2">
      <div role="alert">
        {!compact && <p className="font-semibold text-bad">{problem.title}</p>}
        {problem.help && <p className="text-soft">{problem.help}</p>}
      </div>
      {problem.fix === "login" && <LoginFields />}
      <div className="flex flex-wrap gap-2">
        {problem.fix === "update" && <button className="btn" onClick={() => go("settings", "updates")}>Update yt-dlp</button>}
        {problem.fix === "tools" && <button className="btn" onClick={() => go("settings", "updates")}>Open Updates</button>}
        {problem.fix !== "none" && problem.fix !== "quality" && <button className="btn" onClick={onRetry}>Try again</button>}
      </div>
      {problem.detail && (
        <details className="text-[13px]">
          <summary className="inline-flex items-center gap-1 text-soft hover:text-ink"><ChevronRight size={14} className="chevron" />Technical details</summary>
          <p className="mt-1 break-words font-mono text-xs select-text">{problem.detail}</p>
        </details>
      )}
    </div>
  );
}
