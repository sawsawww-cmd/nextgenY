import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Bootstrap,
  Capabilities,
  ComponentStatus,
  Draft,
  MediaInfo,
  PlaylistItem,
  Preset,
  Queue,
  Settings,
  Source,
  Task,
  UpdateInfo,
} from "../types";

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  analyze: (requestId: string, source: Source) =>
    invoke<MediaInfo>("analyze_source", { requestId, source }),
  trackVersions: (requestId: string, mediaKey: string) =>
    invoke<MediaInfo[]>("track_versions", { requestId, mediaKey }),
  playlist: (requestId: string, url: string) =>
    invoke<PlaylistItem[]>("analyze_playlist", { requestId, url }),
  cancelAnalysis: (requestId: string) => invoke("cancel_analysis", { requestId }),
  preview: (mediaKey: string, index = 0, time?: number) =>
    invoke<string>("thumbnail_preview", { mediaKey, index, time }),
  filename: (media: MediaInfo) => invoke<string>("filename_for", { media }),
  caps: (testHardware = false) => invoke<Capabilities>("media_capabilities", { testHardware }),
  create: (drafts: Draft[]) => invoke<string[]>("create_jobs", { drafts }),
  queue: () => invoke<Queue>("get_jobs"),
  action: (id: string, action: string) => invoke("queue_action", { id, action }),
  move: (id: string, direction: number) => invoke("move_job", { id, direction }),
  pause: (paused: boolean) => invoke("set_queue_paused", { paused }),
  clearHistory: () => invoke("clear_history"),
  saveSettings: (settings: Settings) => invoke("save_settings", { settings }),
  chooseFolder: (initial?: string) => invoke<string | null>("choose_folder", { initial }),
  chooseFile: () => invoke<string | null>("choose_file", { kind: "media" }),
  readLinks: () => invoke<string | null>("read_links_file"),
  specialFolder: (which: "desktop" | "downloads") => invoke<string>("special_folder", { which }),
  readClipboard: () => invoke<string>("read_clipboard"),
  writeClipboard: (value: string) => invoke("write_clipboard", { value }),
  file: (id: string, reveal: boolean) => invoke("open_output", { id, reveal }),
  folder: (path: string) => invoke("open_folder", { path }),
  openTrack: (mediaKey: string, audio: boolean) => invoke("open_track", { mediaKey, audio }),
  existing: (ids: string[]) => invoke<string[]>("existing_outputs", { ids }),
  presets: () => invoke<Preset[]>("load_presets"),
  savePresets: (presets: Preset[]) => invoke("save_presets", { presets }),
  components: () => invoke<ComponentStatus[]>("engine_status"),
  checkUpdate: () => invoke<UpdateInfo>("check_component_update"),
  installUpdate: () => invoke<UpdateInfo>("install_component_update"),
  restore: () => invoke("restore_component"),
  clearCache: () => invoke("clear_cache"),
  diagnostics: (action: "open" | "export" | "clear") => invoke("diagnostics", { action }),
  onQueue: (receive: (value: Queue) => void) =>
    listen<Queue>("queue-updated", (event) => receive(event.payload)),
  onProgress: (receive: (value: Task) => void) =>
    listen<Task>("download-progress", (event) => receive(event.payload)),
  onFinished: (receive: (value: Task) => void) =>
    listen<Task>("download-finished", (event) => receive(event.payload)),
  onTray: (receive: (value: string) => void) =>
    listen<string>("tray-action", (event) => receive(event.payload)),
};
