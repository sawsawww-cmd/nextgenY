export type Language = "ru" | "en";
export type Theme = "dark" | "light" | "system";
export type View = "download" | "convert" | "history" | "settings";
export type Mode =
  "video" | "audio" | "thumbnail" | "clipVideo" | "clipAudio" | "frame" | "subtitle";
export type Tab = "video" | "audio" | "thumbnail" | "clipVideo" | "subtitle";
export type Stage =
  | "queued"
  | "preparing"
  | "downloading"
  | "pausing"
  | "paused"
  | "merging"
  | "converting"
  | "trimming"
  | "writingMetadata"
  | "finalizing"
  | "completed"
  | "failed"
  | "cancelled"
  | "interrupted";
export type Source = { kind: "remote"; url: string } | { kind: "local"; path: string };
export type Conflict = "number" | "refuse" | "replace";

export interface AppError {
  code: string;
  detail?: string;
}
export interface MediaFormat {
  id: string;
  ext: string;
  width?: number | null;
  height?: number | null;
  fps?: number | null;
  videoCodec?: string | null;
  audioCodec?: string | null;
  bitrate?: number | null;
  audioBitrate?: number | null;
  bytes?: number | null;
  estimated: boolean;
  language?: string | null;
  dynamicRange?: string | null;
  sampleRate?: number | null;
  channels?: number | null;
}
export interface Thumbnail {
  url: string;
  width?: number | null;
  height?: number | null;
}
export interface Subtitle {
  language: string;
  name?: string | null;
  automatic: boolean;
}
export interface MediaInfo {
  key: string;
  source: Source;
  id?: string | null;
  title: string;
  author?: string | null;
  date?: string | null;
  duration?: number | null;
  startHint?: number | null;
  platform: string;
  trackUrl?: string;
  trackPreviewOnly?: boolean;
  trackAudio?: { url: string; platform: string; title: string };
  formats: MediaFormat[];
  thumbnails: Thumbnail[];
  subtitles: Subtitle[];
  live: boolean;
}
export interface PlaylistItem {
  url: string;
  title: string;
  duration?: number | null;
}
export interface VideoOptions {
  formatId?: string;
  codec?: string;
  width?: number;
  height?: number;
  fps?: number;
  interpolate?: boolean;
  bitrate?: number;
  maxSizeMib?: number;
  rateControl?: "auto" | "cbr" | "vbr" | "quality";
  quality?: number;
  speed?: string;
  hardware?: string;
  toneMap?: boolean;
}
export type Tags = Partial<
  Record<"title" | "artist" | "album" | "date" | "genre" | "track" | "comment", string>
>;
export interface AudioOptions {
  formatId?: string;
  codec?: string;
  bitrate?: number;
  sampleRate?: number;
  channels?: number;
  normalize?: boolean;
  tags: Tags;
  cover?: boolean;
}
export interface ImageOptions {
  index: number;
  quality?: number;
  width?: number;
  height?: number;
  time?: number;
}
export interface Trim {
  start: number;
  end: number;
  fast: boolean;
  partial: boolean;
}
export interface Options {
  mode: Mode;
  container: string;
  name: string;
  folder: string;
  conflict: Conflict;
  video: VideoOptions;
  audio: AudioOptions;
  image: ImageOptions;
  subtitle: { language: string; automatic: boolean; application?: "embed" | "burn" };
  trim?: Trim;
}
export interface Draft {
  mediaKey: string;
  options: Options;
}
export interface TaskSpec {
  source: Source;
  title: string;
  platform: string;
  thumbnail?: Thumbnail | null;
  options: Options;
}
export interface Progress {
  ratio?: number | null;
  received?: number | null;
  total?: number | null;
  speed?: number | null;
  eta?: number | null;
  elapsed?: number | null;
  note?: string | null;
}
export interface Output {
  path: string;
  extension: string;
  bytes: number;
  duration?: number | null;
  width?: number | null;
  height?: number | null;
  fps?: number | null;
  videoCodec?: string | null;
  audioCodec?: string | null;
  bitrate?: number | null;
  sampleRate?: number | null;
  channels?: number | null;
}
export interface Task {
  id: string;
  created: number;
  updated: number;
  order: number;
  stage: Stage;
  spec: TaskSpec;
  progress: Progress;
  output?: Output | null;
  error?: AppError | null;
}
export interface Queue {
  paused: boolean;
  tasks: Task[];
}
export interface Settings {
  language: Language;
  theme: Theme;
  animations: boolean;
  autoAnalyze: boolean;
  monitorClipboard: boolean;
  history: boolean;
  notifications: boolean;
  tray: boolean;
  folder: string;
  audioFolder?: string | null;
  videoFolder?: string | null;
  rememberOptions: boolean;
  downloads: number;
  encodes: number;
  retries: number;
  timeout: number;
  rateLimit?: number | null;
  threads: number;
  resume: boolean;
  filenameTemplate: string;
}
export interface Bootstrap {
  settings: Settings;
  queue: Queue;
  version: string;
  ready: boolean;
}
export interface Capabilities {
  encoders: string[];
  hardware: string[];
  frameInterpolation: boolean;
  toneMapping: boolean;
  burnSubtitles: boolean;
}
export interface ComponentStatus {
  name: string;
  version?: string | null;
  source: string;
}
export interface UpdateInfo {
  current: string;
  latest: string;
  source: string;
}
export interface Preset {
  name: string;
  mode: Mode;
  container: string;
  video: VideoOptions;
  audio: AudioOptions;
}

export const initialSettings: Settings = {
  language: "ru",
  theme: "dark",
  animations: true,
  autoAnalyze: true,
  monitorClipboard: false,
  history: true,
  notifications: true,
  tray: false,
  folder: "",
  rememberOptions: true,
  downloads: 2,
  encodes: 1,
  retries: 2,
  timeout: 20,
  threads: 2,
  resume: true,
  filenameTemplate: "{title}",
};
