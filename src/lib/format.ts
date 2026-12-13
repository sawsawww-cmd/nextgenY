import type {
  Language,
  MediaFormat,
  MediaInfo,
  Mode,
  Options,
  Settings,
  Stage,
  Task,
} from "../types";

export const activeStages: Stage[] = [
  "preparing",
  "downloading",
  "pausing",
  "merging",
  "converting",
  "trimming",
  "writingMetadata",
  "finalizing",
];

export const isVideo = (mode: Mode) => mode === "video" || mode === "clipVideo";
export const isAudio = (mode: Mode) => mode === "audio" || mode === "clipAudio";
export const isClip = (mode: Mode) => mode === "clipVideo" || mode === "clipAudio";
export const isImage = (mode: Mode) => mode === "thumbnail" || mode === "frame";
export const isHistory = (task: Task) => ["completed", "failed", "cancelled"].includes(task.stage);

export function normalizeOptions<T>(data: T): T {
  return JSON.parse(JSON.stringify(data), (_key, value) =>
    value === null ? undefined : value,
  ) as T;
}

export function links(text: string): string[] {
  const matches = text.match(/https?:\/\/[^\s<>"']+/gi) ?? [];
  const unique = new Set<string>();
  for (const value of matches) {
    try {
      const url = new URL(value);
      if (!url.username && !url.password && value.length <= 8192) unique.add(url.href);
    } catch {
      // Pasted text can include incomplete URLs.
    }
  }
  return [...unique].slice(0, 64);
}

export function platformHint(url: string): string | null {
  try {
    const host = new URL(url).hostname;
    const rule = [
      [/^(.+\.)?(youtube\.com|youtu\.be)$/, "YouTube"],
      [/^(.+\.)?vimeo\.com$/, "Vimeo"],
      [/^(.+\.)?tiktok\.com$/, "TikTok"],
      [/^(.+\.)?soundcloud\.com$/, "SoundCloud"],
      [/^(open\.spotify\.com|spotify\.link)$/, "Spotify"],
      [/^music\.yandex\.(ru|by|kz|com)$/, "Yandex Music"],
      [/^share\.sk-lane\.com$/, "Lane"],
      [/^(.+\.)?reddit\.com$/, "Reddit"],
      [/^(.+\.)?twitch\.tv$/, "Twitch"],
      [/^(.+\.)?bandcamp\.com$/, "Bandcamp"],
      [/^(.+\.)?(x\.com|twitter\.com)$/, "X"],
    ] as const;
    return rule.find(([pattern]) => pattern.test(host))?.[1] ?? host;
  } catch {
    return null;
  }
}

export function parseTime(value: string): number | undefined {
  const parts = value.trim().replace(",", ".").split(":");
  const last = parts.pop();
  if (
    !last ||
    !/^\d+(\.\d{1,3})?$/.test(last) ||
    parts.length > 2 ||
    parts.some((item) => !/^\d+$/.test(item))
  )
    return undefined;
  const seconds = Number(last);
  if (parts.length && seconds >= 60) return undefined;
  if (parts.length === 2 && Number(parts[1]) >= 60) return undefined;
  const result = [...parts, last].reduce((time, part) => time * 60 + Number(part), 0);
  return Number.isFinite(result) ? result : undefined;
}

export function time(seconds?: number | null, precise = false): string {
  if (seconds == null || !Number.isFinite(seconds)) return "—";
  const millis = Math.round(Math.max(0, seconds) * 1000);
  const whole = Math.floor(millis / 1000);
  const hours = Math.floor(whole / 3600);
  const minutes = Math.floor((whole % 3600) / 60);
  const digits = (value: number) => value.toString().padStart(2, "0");
  const base =
    (hours || precise ? digits(hours) + ":" : "") + digits(minutes) + ":" + digits(whole % 60);
  return precise ? base + "." + (millis % 1000).toString().padStart(3, "0") : base;
}

export function bytes(value: number | null | undefined, lang: Language): string {
  if (value == null || value < 0 || !Number.isFinite(value)) return "—";
  const units = lang === "ru" ? ["Б", "КБ", "МБ", "ГБ", "ТБ"] : ["B", "KB", "MB", "GB", "TB"];
  const unit =
    value === 0
      ? 0
      : Math.max(0, Math.min(units.length - 1, Math.floor(Math.log(value) / Math.log(1024))));
  return (
    new Intl.NumberFormat(lang, { maximumFractionDigits: unit > 0 ? 1 : 0 }).format(
      value / 1024 ** unit,
    ) +
    " " +
    units[unit]
  );
}

export function date(timestamp: number, language: Language): string {
  return new Intl.DateTimeFormat(language, {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(timestamp);
}

export function shortCodec(codec?: string | null): string {
  if (!codec || codec === "unknown") return "";
  const head = codec.split(".")[0];
  return (
    (
      {
        avc1: "H.264",
        h264: "H.264",
        hev1: "HEVC",
        hvc1: "HEVC",
        hevc: "HEVC",
        av01: "AV1",
        av1: "AV1",
        vp8: "VP8",
        vp08: "VP8",
        vp9: "VP9",
        vp09: "VP9",
        mp4a: "AAC",
        aac: "AAC",
        pcm_s16le: "PCM",
      } as Record<string, string>
    )[head] ?? head.toUpperCase()
  );
}

export function qualityLabel(format: MediaFormat, language: Language): string {
  const metrics = [
    format.width && format.height
      ? format.width + " × " + format.height
      : format.height
        ? format.height + "p"
        : "",
    format.fps ? Number(format.fps.toFixed(3)) + " fps" : "",
    shortCodec(format.videoCodec),
    format.dynamicRange && format.dynamicRange !== "SDR" ? format.dynamicRange : "",
  ].filter(Boolean);
  if (!metrics.length && format.ext) metrics.push(format.ext.toUpperCase());
  if (format.bytes) metrics.push((format.estimated ? "≈ " : "") + bytes(format.bytes, language));
  return metrics.join(" · ") || format.id;
}

export function audioLabel(format: MediaFormat): string {
  return (
    [
      shortCodec(format.audioCodec),
      format.language,
      format.audioBitrate ? Math.round(format.audioBitrate) + " kb/s" : "",
      format.sampleRate ? format.sampleRate + " Hz" : "",
      format.ext.toUpperCase(),
    ]
      .filter(Boolean)
      .join(" · ") || format.id
  );
}

export function cleanName(input: string, extension?: string | null): string {
  let name = input
    .replace(/[<>:"/\\|?*\u0000-\u001f\u007f]/g, "_")
    .trim()
    .replace(/[. ]+$/, "");
  if (extension && name.toLowerCase().endsWith("." + extension.toLowerCase())) {
    name = name.slice(0, -extension.length - 1).replace(/[. ]+$/, "");
  }
  if (/^(CON|PRN|AUX|NUL|COM[1-9¹²³]|LPT[1-9¹²³]|CONIN\$|CONOUT\$)\s*(\.|$)/i.test(name))
    name = "_" + name;
  let usable = "";
  for (const char of name) {
    if (usable.length + char.length > 168) break;
    usable += char;
  }
  return usable.replace(/[. ]+$/, "") || "media";
}

export function extension(options: Options, media?: MediaInfo | null): string | null {
  if (options.container === "alac") return "m4a";
  if (options.container !== "source") return options.container;
  if (options.mode === "thumbnail") return null;
  const tracks = media?.formats.filter((format) => format.audioCodec) ?? [];
  const track =
    tracks.find((format) => format.id === options.audio.formatId) ??
    tracks.find((format) => !format.videoCodec) ??
    tracks[0];
  const codec = track?.audioCodec?.split(".")[0] ?? "";
  if (codec.startsWith("pcm_")) return "wav";
  return (
    (
      {
        mp3: "mp3",
        aac: "m4a",
        mp4a: "m4a",
        alac: "m4a",
        opus: "opus",
        vorbis: "ogg",
        flac: "flac",
      } as Record<string, string>
    )[codec] ?? "mka"
  );
}

export function defaultOptions(mode: Mode, settings: Settings, media?: MediaInfo | null): Options {
  const start = Math.min(media?.startHint ?? 0, Math.max(0, (media?.duration ?? 1) - 0.05));
  const end = Math.min(media?.duration ?? start + 30, start + 30);
  const format = isAudio(mode)
    ? "mp3"
    : mode === "frame"
      ? "jpg"
      : mode === "thumbnail"
        ? "source"
        : mode === "subtitle"
          ? "srt"
          : "mkv";
  return {
    mode,
    container: format,
    name: media?.title ?? "",
    folder:
      (isAudio(mode) ? settings.audioFolder : isVideo(mode) ? settings.videoFolder : null) ||
      settings.folder,
    conflict: "number",
    video: {},
    audio: { tags: {} },
    image: { index: 0, time: mode === "frame" ? start : undefined },
    subtitle: {
      language: media?.subtitles[0]?.language ?? "",
      automatic: media?.subtitles[0]?.automatic ?? false,
    },
    trim: isClip(mode) ? { start, end, fast: false, partial: true } : undefined,
  };
}

export function aggregate(tasks: Task[]): number | null {
  if (!tasks.length) return null;
  if (tasks.length === 1) return tasks[0].progress.ratio ?? null;
  if (
    tasks.some(
      (task) =>
        task.stage !== "downloading" ||
        task.progress.total == null ||
        task.progress.received == null,
    )
  )
    return null;
  const total = tasks.reduce((sum, task) => sum + (task.progress.total ?? 0), 0);
  return total > 0
    ? tasks.reduce((sum, task) => sum + (task.progress.received ?? 0), 0) / total
    : null;
}
