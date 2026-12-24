import { invoke } from "@tauri-apps/api/core";
import type { Catalog, ExtensionStatus, Job, JobOptions, NewJob, Preview, Problem, Settings, ToolName, ToolStatus } from "./types";

export const api = {
  snapshot: () => invoke<{ jobs: Job[]; settings: Settings; defaults: Settings }>("snapshot"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  toolsStatus: () => invoke<ToolStatus[]>("tools_status"),
  latestYtdlp: (nightly: boolean) => invoke<string>("latest_ytdlp", { nightly }),
  installTool: (tool: ToolName, nightly: boolean) => invoke<void>("install_tool", { tool, nightly }),
  loadCatalog: () => invoke<Catalog>("load_catalog"),
  probe: (id: string, url: string, options: JobOptions) => invoke<Preview>("probe_url", { id, url, options }),
  cancelProbe: (id: string, url: string) => invoke<void>("cancel_probe", { id, url }),
  addJobs: (jobs: NewJob[]) => invoke<void>("add_jobs", { jobs }),
  stop: (ids: string[]) => invoke<void>("stop_jobs", { ids }),
  resume: (ids: string[], login?: JobOptions) => invoke<void>("resume_jobs", { ids, login: login ?? null }),
  remove: (ids: string[]) => invoke<void>("remove_jobs", { ids }),
  log: (id: string) => invoke<string[]>("job_log", { id }),
  previewCommand: (url: string, options: JobOptions) => invoke<string>("preview_command", { url, options }),
  runLookup: (name: string, url: string, options: JobOptions) => invoke<string>("run_lookup", { name, url, options }),
  openFile: (id: string) => invoke<void>("open_file", { id }),
  showFile: (id: string) => invoke<void>("show_file", { id }),
  saveCookies: (text: string) => invoke<string>("save_cookies", { text }),
  extensionStatus: () => invoke<ExtensionStatus>("extension_status"),
  connectBrowsers: (on: boolean) => invoke<void>("connect_browsers", { on }),
  takeLinks: () => invoke<string[]>("take_links"),
  openFolder: () => invoke<void>("open_folder"),
};

export function toProblem(e: unknown): Problem {
  if (e && typeof e === "object" && "title" in e) return e as Problem;
  return { title: String(e), help: "", fix: "none", detail: "" };
}
