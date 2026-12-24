import { listen } from "@tauri-apps/api/event";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { create } from "zustand";
import { api, toProblem } from "../lib/api";
import type { PageId } from "../lib/settings";
import type { Catalog, Job, JobOptions, Settings, ToolName, ToolStatus } from "../lib/types";

export type Page = "download" | "settings";

/** Options that accept an empty value on purpose. */
const MAY_BE_EMPTY = ["--proxy", "--impersonate", "--output-na-placeholder"];

type AppState = {
  page: Page;
  /** Which part of Settings is open. */
  section: PageId;
  settings: Settings | null;
  /** What a fresh install starts with. */
  defaults: Settings | null;
  jobs: Job[];
  tools: ToolStatus[] | null;
  installing: { tool: ToolName; done: number; total: number | null } | null;
  catalog: Catalog | null;
  catalogError: string;
  notice: string;
  undo: (() => void) | null;
  go: (page: Page, section?: PageId) => void;
  say: (notice: unknown, undo?: () => void) => void;
  change: (settings: Partial<Settings>) => void;
  set: (options: Partial<JobOptions>) => void;
  refreshTools: () => Promise<void>;
  install: (tools: ToolName[]) => Promise<void>;
  loadCatalog: () => Promise<void>;
};

let saving: ReturnType<typeof setTimeout> | undefined;

export const useApp = create<AppState>((setState, get) => ({
  page: "download",
  section: "general",
  settings: null,
  defaults: null,
  jobs: [],
  tools: null,
  installing: null,
  catalog: null,
  catalogError: "",
  notice: "",
  undo: null,
  go: (page, section) => setState(section ? { page, section } : { page }),
  say: (notice, undo) => setState({ notice: typeof notice === "string" ? notice : toProblem(notice).title, undo: undo ?? null }),
  change: (part) => {
    const settings = { ...get().settings!, ...part };
    setState({ settings });
    clearTimeout(saving);
    // Clip times belong to one download, so they aren't kept for next time.
    const saved = { ...settings, options: { ...settings.options, clipStart: "", clipEnd: "" } };
    saving = setTimeout(() => api.saveSettings(saved).catch(get().say), 300);
  },
  set: (options) => get().change({ options: { ...get().settings!.options, ...options } }),
  refreshTools: async () => setState({ tools: await api.toolsStatus() }),
  install: async (tools) => {
    try {
      for (const tool of tools) {
        setState({ installing: { tool, done: 0, total: null } });
        await api.installTool(tool, get().settings!.nightly);
        await get().refreshTools();
        if (tool === "ytdlp") {
          setState({ catalog: null });
          void get().loadCatalog();
        }
      }
    } catch (e) {
      get().say(e);
    } finally {
      setState({ installing: null });
    }
  },
  loadCatalog: async () => {
    try {
      setState({ catalog: await api.loadCatalog(), catalogError: "" });
    } catch (e) {
      setState({ catalogError: toProblem(e).title });
    }
  },
}));

/** Tells people about finished downloads while they're doing something else. */
async function announce(before: Job[], after: Job[]) {
  if (document.hasFocus() || !useApp.getState().settings?.notify) return;
  const wasActive = new Set(before.filter((j) => j.status === "running").map((j) => j.id));
  const ended = after.filter((j) => wasActive.has(j.id) && ["done", "partial", "failed"].includes(j.status));
  if (!ended.length || !((await isPermissionGranted()) || (await requestPermission()) === "granted")) return;
  for (const job of ended) sendNotification({ title: job.status === "done" ? "Download finished" : job.activity, body: job.title });
}

/** The options as they should be sent: half-filled advanced ones are left out. */
export function readyOptions(options: JobOptions): JobOptions {
  const complete = options.advanced.filter((o) => MAY_BE_EMPTY.includes(o.name) || o.values.every((v) => v !== ""));
  return { ...options, advanced: complete };
}

export async function start() {
  const { say, refreshTools, loadCatalog } = useApp.getState();
  try {
    // Listening comes first so nothing that happens during loading is missed.
    await Promise.all([
      listen<Job[]>("jobs", (e) => {
        void announce(useApp.getState().jobs, e.payload);
        useApp.setState({ jobs: e.payload });
      }),
      listen<Job>("job", ({ payload: job }) =>
        useApp.setState((s) => ({ jobs: s.jobs.map((j) => (j.id === job.id ? job : j)) })),
      ),
      listen<{ tool: ToolName; done: number; total: number | null }>("install", (e) => useApp.setState({ installing: e.payload })),
    ]);
    const { jobs, settings, defaults } = await api.snapshot();
    useApp.setState({ jobs, settings, defaults });
    await refreshTools();
    await loadCatalog();
  } catch (e) {
    say(e);
  }
}
