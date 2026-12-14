<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import mark from "../assets/nextgenY.svg";
  import spotifyBlack from "../assets/spotify/drawable-nodpi/spotify_logo_black.png";
  import spotifyWhite from "../assets/spotify/drawable-nodpi/spotify_logo_white.png";
  import ChannelCredit from "./components/ChannelCredit.svelte";
  import Editor from "./components/Editor.svelte";
  import History from "./components/History.svelte";
  import Icon from "./components/Icon.svelte";
  import MediaSummary from "./components/MediaSummary.svelte";
  import QueuePanel from "./components/QueuePanel.svelte";
  import SettingsView from "./components/Settings.svelte";
  import TaskRow from "./components/TaskRow.svelte";
  import Wave from "./components/Wave.svelte";
  import { api } from "./lib/api";
  import {
    activeStages,
    aggregate,
    bytes,
    defaultOptions,
    isAudio,
    isClip,
    isHistory,
    isImage,
    isVideo,
    links,
    normalizeOptions,
    platformHint,
    time,
  } from "./lib/format";
  import { asError, errorText, translator } from "./lib/i18n";
  import { initialSettings } from "./types";
  import type {
    AppError,
    Capabilities,
    Draft,
    MediaInfo,
    Mode,
    Options,
    PlaylistItem,
    Preset,
    Queue,
    Settings,
    Source,
    Tab,
    Task,
    View,
  } from "./types";

  type BatchItem = PlaylistItem & { selected: boolean };

  let view = $state<View>("download");
  let settings = $state<Settings>({ ...initialSettings });
  let queue = $state<Queue>({ paused: false, tasks: [] });
  let caps = $state<Capabilities | null>(null);
  let ready = $state<boolean | null>(null);
  let version = $state("");
  let media = $state<MediaInfo | null>(null);
  let trackOriginal = $state<MediaInfo | null>(null);
  let trackVersions = $state<MediaInfo[] | null>(null);
  let trackVersionsOpen = $state(false);
  let trackRequestId = $state<string | undefined>(undefined);
  let raw = $state("");
  let input = $state<HTMLTextAreaElement>();
  let preview = $state<string | undefined>(undefined);
  let posters = new Map<string, string>();
  let options = $state<Options>(defaultOptions("video", initialSettings));
  let mode = $state<Mode>("video");
  let openQueue = $state(false);
  let more = $state(false);
  let loading = $state(false);
  let createBusy = $state(false);
  let analysisError = $state<AppError | null>(null);
  let alert = $state<AppError | null>(null);
  let detail = $state<AppError | null>(null);
  let historyConfirm = $state(false);
  let notice = $state<{ text: string; task?: Task } | null>(null);
  let feedback = $state<"completed" | "failed" | "idle">("idle");
  let feedbackTimeout: ReturnType<typeof setTimeout> | undefined;
  let noticeTimeout: ReturnType<typeof setTimeout> | undefined;
  let debounce: ReturnType<typeof setTimeout> | undefined;
  let analysisId: string | undefined;
  let batchId: string | undefined;
  let batchCancel = false;
  let existing = $state<Set<string> | null>(null);
  let presets = $state<Preset[]>([]);
  let batch = $state<BatchItem[]>([]);
  let batchOpen = $state(false);
  let batchLoading = $state(false);
  let clipboardCandidate = $state("");
  let visible = $state(true);
  let drag = $state(false);
  let cachedClipboard = "";
  let previewGeneration = 0;

  const t = $derived(translator(settings.language));
  const validLinks = $derived(links(raw));
  const hint = $derived(validLinks[0] ? platformHint(validLinks[0]) : null);
  const trackMissingAudio = $derived(!!(media?.trackUrl && !media.trackAudio));
  const active = $derived(queue.tasks.filter((task) => activeStages.includes(task.stage)));
  const progress = $derived(aggregate(active));
  const recent = $derived(
    queue.tasks
      .filter((task) => task.stage === "completed")
      .sort((left, right) => right.updated - left.updated)
      .slice(0, 3),
  );
  const selected = $derived(batch.filter((item) => item.selected));
  const hasPlaylist = $derived(
    validLinks[0]
      ? (() => {
          const link = new URL(validLinks[0]);
          return link.searchParams.has("list") || link.pathname.startsWith("/playlist");
        })()
      : false,
  );

  const nav = [
    { view: "download", icon: "download", key: "download", hotkey: "Ctrl L" },
    { view: "convert", icon: "convert", key: "convert", hotkey: "Ctrl O" },
    { view: "history", icon: "history", key: "history", hotkey: "Ctrl H" },
  ] as const;
  const tabs: { mode: Tab; icon: string }[] = [
    { mode: "video", icon: "video" },
    { mode: "audio", icon: "audio" },
    { mode: "thumbnail", icon: "image" },
    { mode: "clipVideo", icon: "clip" },
    { mode: "subtitle", icon: "subtitles" },
  ];

  $effect(() => {
    document.documentElement.lang = settings.language;
  });

  onMount(() => {
    let alive = true;
    const removers: (() => void)[] = [];
    const add = async (promise: Promise<() => void>) => {
      try {
        const remove = await promise;
        if (alive) removers.push(remove);
        else remove();
      } catch {
        /* Event sources are supplied by the desktop shell. */
      }
    };
    void add(api.onQueue((snapshot) => (queue = snapshot)));
    void add(
      api.onProgress((event) => {
        const current = queue.tasks.find((item) => item.id === event.id);
        if (current && !isHistory(current))
          queue = {
            ...queue,
            tasks: queue.tasks.map((item) => (item.id === event.id ? event : item)),
          };
      }),
    );
    void add(
      api.onFinished((task) => {
        if (task.stage === "completed" || task.stage === "failed") {
          feedback = task.stage;
          clearTimeout(feedbackTimeout);
          feedbackTimeout = setTimeout(() => (feedback = "idle"), 12000);
        }
        if (settings.notifications && task.stage === "completed") message(t("finished"), task);
        if (settings.notifications && task.stage === "failed" && task.error) showError(task.error);
      }),
    );
    void add(
      api.onTray((action) => {
        if (action === "jobs") openQueue = true;
        else if (action === "paste") void paste();
      }),
    );
    void add(
      getCurrentWebview().onDragDropEvent((event) => {
        drag = event.payload.type === "enter" || event.payload.type === "over";
        if (event.payload.type === "drop" && event.payload.paths[0]) {
          const path = event.payload.paths[0];
          void loadLocal(path);
        }
      }),
    );
    void api
      .bootstrap()
      .then((data) => {
        if (!alive) return;
        queue = data.queue;
        settings = data.settings;
        version = data.version;
        ready = data.ready;
        options = defaultOptions(mode, settings, media);
        performance.mark("nextgeny-ui-ready");
      })
      .catch((error) => {
        ready = false;
        showError(asError(error));
      });
    void api
      .presets()
      .then((value) => {
        if (alive) presets = value;
      })
      .catch(() => {});
    const visibility = () => (visible = !document.hidden);
    visibility();
    document.addEventListener("visibilitychange", visibility);
    return () => {
      alive = false;
      for (const remove of removers) remove();
      document.removeEventListener("visibilitychange", visibility);
      clearTimeout(debounce);
      clearTimeout(noticeTimeout);
      clearTimeout(feedbackTimeout);
    };
  });

  function message(text: string, task?: Task) {
    notice = { text, task };
    clearTimeout(noticeTimeout);
    noticeTimeout = setTimeout(() => (notice = null), task ? 9000 : 3600);
  }

  function showError(error: AppError) {
    if (error.code !== "cancelled") alert = error;
  }

  function setView(next: View) {
    if (
      view !== next &&
      (next === "download" || next === "convert") &&
      media &&
      (media.source.kind === "local") !== (next === "convert")
    ) {
      media = null;
      preview = undefined;
      options = defaultOptions(mode, settings);
      cancelAnalysis();
    }
    view = next;
    more = false;
    if (next === "history") void refreshExisting();
  }

  async function refreshExisting() {
    const ids = queue.tasks.filter((task) => !!task.output).map((task) => task.id);
    try {
      existing = new Set(await api.existing(ids.slice(0, 1000)));
    } catch {
      existing = null;
    }
  }

  function cancelAnalysis() {
    clearTimeout(debounce);
    if (analysisId) void api.cancelAnalysis(analysisId).catch(() => {});
    analysisId = undefined;
    loading = false;
    cancelTrackSearch();
    trackVersions = null;
    trackVersionsOpen = false;
  }

  function clearSource() {
    cancelAnalysis();
    raw = "";
    batch = [];
    batchOpen = false;
    media = null;
    preview = undefined;
    analysisError = null;
    void focusInput();
  }

  async function focusInput() {
    setView("download");
    await tick();
    input?.focus();
  }

  function inputValue(value: string, pasted = false) {
    analysisError = null;
    if (value !== raw) {
      cancelAnalysis();
      media = null;
      preview = undefined;
    }
    raw = value;
    clipboardCandidate = "";
    const urls = links(value);
    if (urls.length > 1) {
      batch = urls.map((url) => ({ url, title: url, selected: true }));
    } else if (!batchOpen) batch = [];
    if (urls.length && settings.autoAnalyze) {
      debounce = setTimeout(() => void analyzeLink(urls[0]), pasted ? 100 : 950);
    }
  }

  async function analyzeLink(link = validLinks[0]) {
    if (!link) {
      analysisError = { code: "invalidUrl" };
      return;
    }
    setView("download");
    await analyze({ kind: "remote", url: link });
  }

  async function analyze(source: Source, restore?: Options) {
    cancelAnalysis();
    const id = crypto.randomUUID();
    analysisId = id;
    loading = true;
    analysisError = null;
    try {
      const next = await api.analyze(id, source);
      // The native operation may have returned just before it received cancellation.
      if (analysisId !== id) return;
      media = next;
      trackOriginal = next.trackUrl && !next.trackPreviewOnly ? next : null;
      preview = undefined;
      if (next.trackUrl && !next.trackAudio) return;
      mode = available(restore?.mode ?? (next.trackAudio ? "audio" : mode), next);
      options = defaultOptions(mode, settings, next);
      let suggested = next.title;
      try {
        suggested = await api.filename(next);
      } catch {
        /* The source title remains a valid default. */
      }
      if (analysisId !== id) return;
      options.name = suggested;
      if (restore) {
        options = { ...normalizeOptions(restore), mode };
      } else {
        const remembered = rememberedOptions(mode);
        if (remembered && options.container !== "source") {
          options.container = remembered.container;
          options.video = { ...remembered.video, formatId: undefined };
          options.audio = { ...remembered.audio, formatId: undefined, cover: false, tags: {} };
        }
      }
      if (!next.trackUrl) void loadPreview(0);
      void loadCaps();
    } catch (error) {
      if (analysisId === id && asError(error).code !== "cancelled") analysisError = asError(error);
    } finally {
      if (analysisId === id) {
        analysisId = undefined;
        loading = false;
      }
    }
  }

  function available(mode: Mode, item: MediaInfo): Mode {
    if (canUse(mode, item)) return mode;
    if (mode === "thumbnail" && canUse("frame", item)) return "frame";
    if (canUse("video", item)) return "video";
    if (canUse("audio", item)) return "audio";
    return "thumbnail";
  }

  function canUse(mode: Mode, item: MediaInfo): boolean {
    if (item.trackUrl && (!item.trackAudio || !isAudio(mode))) return false;
    if (mode === "thumbnail") return item.thumbnails.length > 0;
    if (mode === "subtitle") return item.subtitles.length > 0;
    if (isClip(mode) && !item.duration) return false;
    if (isAudio(mode)) return item.formats.some((format) => !!format.audioCodec);
    return item.formats.some((format) => !!format.videoCodec);
  }

  function tabIsActive(tab: Tab) {
    if (tab === "clipVideo") return isClip(mode);
    if (tab === "thumbnail") return isImage(mode);
    return tab === mode;
  }

  function setMode(next: Mode) {
    if (next === "thumbnail" && media && !canUse("thumbnail", media) && canUse("frame", media))
      next = "frame";
    if (next === "clipVideo" && media && !canUse("clipVideo", media) && canUse("clipAudio", media))
      next = "clipAudio";
    if (mode === next) return;
    const before = options;
    mode = next;
    options = defaultOptions(next, settings, media);
    options.name = before.name;
    if (before.folder && !settings.audioFolder && !settings.videoFolder)
      options.folder = before.folder;
    if (isClip(next) && isClip(before.mode)) options.trim = before.trim;
    if ((isVideo(next) && isVideo(before.mode)) || (isAudio(next) && isAudio(before.mode))) {
      options.container = before.container;
      options.video = { ...before.video };
      options.audio = { ...before.audio, tags: { ...before.audio.tags } };
    }
  }

  async function loadCaps(test = false) {
    if (caps && !test) return;
    try {
      caps = await api.caps(test);
      if (test) message(caps.hardware.length ? caps.hardware.join(" · ") : t("hardwareNone"));
    } catch (error) {
      if (test) showError(asError(error));
    }
  }

  async function paste() {
    setView("download");
    try {
      const value = await api.readClipboard();
      if (!links(value).length) {
        analysisError = { code: "invalidUrl" };
        return;
      }
      inputValue(value.trim(), true);
      await focusInput();
      if (input) input.setSelectionRange(0, 0);
    } catch (error) {
      showError(asError(error));
    }
  }

  async function checkClipboard() {
    if (!settings.monitorClipboard) return;
    try {
      const [url] = links(await api.readClipboard());
      if (url && url !== cachedClipboard && !raw.includes(url)) clipboardCandidate = url;
      cachedClipboard = url ?? "";
    } catch {
      /* Clipboard monitoring is optional. */
    }
  }

  async function openLocal() {
    try {
      const path = await api.chooseFile();
      if (path) await loadLocal(path);
    } catch (error) {
      showError(asError(error));
    }
  }

  async function loadLocal(path: string, restore?: Options) {
    setView("convert");
    if (isImage(mode)) setMode("video");
    await analyze({ kind: "local", path }, restore);
  }

  async function loadPreview(index: number, seek?: number) {
    const source = media;
    if (!source || (source.source.kind === "remote" && !source.thumbnails[index])) return;
    if (source.source.kind === "local" && !source.formats.some((item) => !!item.videoCodec)) return;
    const seq = ++previewGeneration;
    try {
      const image = await api.preview(source.key, index, seek);
      if (media?.key === source.key && previewGeneration === seq) {
        preview = image;
        posters.set(sourceKey(source.source), image);
        if (posters.size > 16) {
          const oldest = posters.keys().next().value;
          if (oldest) posters.delete(oldest);
        }
      }
    } catch {
      if (seek != null) message(t("noPreview"));
    }
  }

  function sourceKey(source: Source) {
    return source.kind === "local" ? source.path : source.url;
  }
  function poster(task: Task) {
    return posters.get(sourceKey(task.spec.source));
  }

  function showDialog(node: HTMLDialogElement) {
    node.showModal();
  }

  async function chooseFolder() {
    try {
      const path = await api.chooseFolder(options.folder);
      if (path) options.folder = path;
    } catch (error) {
      showError(asError(error));
    }
  }

  async function openFolder(path = options.folder) {
    try {
      if (path) await api.folder(path);
    } catch (error) {
      showError(asError(error));
    }
  }

  function selectLinks(event: ClipboardEvent) {
    const text = event.clipboardData?.getData("text/plain") ?? "";
    if (links(text).length) {
      event.preventDefault();
      inputValue(text.trim(), true);
    }
  }

  function handleDrop(event: DragEvent) {
    const text =
      event.dataTransfer?.getData("text/plain") || event.dataTransfer?.getData("text/uri-list");
    if (!text) return;
    event.preventDefault();
    drag = false;
    inputValue(text, true);
  }

  async function importLinks() {
    more = false;
    try {
      const read = await api.readLinks();
      if (!read) return;
      if (!links(read).length) {
        showError({ code: "invalidUrl" });
        return;
      }
      inputValue(read, true);
      if (batch.length) batchOpen = true;
    } catch (error) {
      showError(asError(error));
    }
  }

  async function openPlaylist() {
    if (!validLinks[0]) {
      analysisError = { code: "invalidUrl" };
      return;
    }
    more = false;
    batchOpen = true;
    batchLoading = true;
    batchCancel = false;
    batchId = crypto.randomUUID();
    try {
      const result = await api.playlist(batchId, validLinks[0]);
      if (!batchCancel) batch = result.map((item) => ({ ...item, selected: false }));
    } catch (error) {
      showError(asError(error));
    } finally {
      batchId = undefined;
      batchLoading = false;
    }
  }

  function cancelBatch() {
    batchCancel = true;
    if (batchId) void api.cancelAnalysis(batchId).catch(() => {});
  }

  function rememberedOptions(kind: Mode): Options | null {
    if (!settings.rememberOptions) return null;
    try {
      const data = localStorage.getItem("options:" + kind);
      return data ? normalizeOptions(JSON.parse(data) as Options) : null;
    } catch {
      return null;
    }
  }

  function storeOptions() {
    if (!settings.rememberOptions || !(isVideo(mode) || isAudio(mode))) return;
    const saved = {
      container: options.container,
      video: { ...options.video, formatId: undefined },
      audio: { ...options.audio, formatId: undefined, tags: {}, cover: false },
    };
    try {
      localStorage.setItem("options:" + mode, JSON.stringify(saved));
    } catch {
      // A completed queue request is independent of browser storage availability.
    }
  }

  function snapshotOptions(): Options {
    return JSON.parse(JSON.stringify(options)) as Options;
  }

  async function create() {
    if (!media || trackMissingAudio || createBusy) return;
    alert = null;
    createBusy = true;
    try {
      await api.create([{ mediaKey: media.key, options: snapshotOptions() }]);
      storeOptions();
      message(t("added"));
    } catch (error) {
      showError(asError(error));
    } finally {
      createBusy = false;
    }
  }

  async function openTrack(key: string, audio = false) {
    try {
      await api.openTrack(key, audio);
    } catch (error) {
      showError(asError(error));
    }
  }

  function cancelTrackSearch() {
    if (trackRequestId) void api.cancelAnalysis(trackRequestId).catch(() => {});
    trackRequestId = undefined;
  }

  async function toggleTrackVersions() {
    trackVersionsOpen = !trackVersionsOpen;
    if (!trackVersionsOpen) {
      cancelTrackSearch();
      return;
    }
    if (!trackOriginal || trackVersions !== null) return;
    const id = crypto.randomUUID();
    trackRequestId = id;
    try {
      const versions = await api.trackVersions(id, trackOriginal.key);
      if (trackRequestId === id) trackVersions = versions;
    } catch (error) {
      if (trackRequestId === id) {
        trackVersionsOpen = false;
        showError(asError(error));
      }
    } finally {
      if (trackRequestId === id) trackRequestId = undefined;
    }
  }

  function chooseTrackVersion(next: MediaInfo) {
    if (!media || createBusy || loading || media.key === next.key) return;
    if (!media.trackAudio && next.trackAudio) {
      mode = "audio";
      options = defaultOptions(mode, settings, next);
      void loadCaps();
    } else {
      options.audio.formatId = undefined;
      if (options.trim && next.duration && options.trim.end > next.duration) {
        options.trim =
          options.trim.start < next.duration
            ? { ...options.trim, end: next.duration }
            : defaultOptions(mode, settings, next).trim;
      }
    }
    media = next;
  }

  async function createBatch() {
    if (!selected.length || batchLoading) return;
    if (selected.length > 64) {
      message(t("batchLimits"));
      return;
    }
    batchLoading = true;
    batchCancel = false;
    const shared = snapshotOptions();
    const drafts: Draft[] = [];
    let skipped = 0;
    try {
      for (const item of selected) {
        if (batchCancel) return;
        batchId = crypto.randomUUID();
        const info = await api.analyze(batchId, { kind: "remote", url: item.url });
        if (info.trackUrl && !info.trackAudio) {
          skipped += 1;
          continue;
        }
        const local = defaultOptions(available(shared.mode, info), settings, info);
        if (local.mode === shared.mode) {
          local.container = shared.container;
          local.folder = shared.folder || local.folder;
          local.video = { ...shared.video, formatId: undefined };
          local.audio = { ...shared.audio, formatId: undefined, cover: false, tags: {} };
        }
        local.name = await api.filename(info);
        drafts.push({ mediaKey: info.key, options: local });
      }
      if (!batchCancel) {
        const summary = skipped ? t("batchTrackSkipped") + " · " + skipped : "";
        if (!drafts.length) {
          message(summary);
          return;
        }
        await api.create(drafts);
        message([t("added") + " · " + drafts.length, summary].filter(Boolean).join(". "));
        batchOpen = false;
        openQueue = true;
      }
    } catch (error) {
      showError(asError(error));
    } finally {
      batchId = undefined;
      batchLoading = false;
    }
  }

  function applyPreset(id: string) {
    if (id.startsWith("saved:")) {
      const saved = presets[Number(id.slice(6))];
      if (saved) {
        const preset = normalizeOptions(saved);
        options.container = preset.container;
        options.video = { ...preset.video };
        options.audio = { ...preset.audio, tags: { ...preset.audio.tags } };
      }
    } else if (id === "best") {
      options.container = "mkv";
      options.video = {};
      options.audio = { tags: {} };
    } else if (["compat", "4k", "small", "discord"].includes(id)) {
      options.container = "mp4";
      options.video = { codec: "h264" };
      options.audio = { codec: "aac", tags: {} };
      const source = media?.formats.find((item) => item.videoCodec && item.height);
      const height = id === "4k" ? 2160 : id === "small" || id === "discord" ? 720 : 0;
      if (height && (!source?.height || source.height > height)) options.video.height = height;
      if (id === "small") {
        options.video.bitrate = 1500;
        options.audio.bitrate = 128;
      }
      if (id === "discord") {
        options.video.maxSizeMib = 10;
        options.audio.bitrate = 96;
      }
    } else if (id === "audio" || id === "original") {
      options.container = id === "audio" ? "mp3" : "source";
      options.audio =
        id === "audio"
          ? {
              bitrate: 320,
              cover: !!media?.thumbnails.length,
              tags: {
                title: media?.title,
                artist: media?.author ?? undefined,
              },
            }
          : { tags: {} };
    }
  }

  async function updatePresets(next: Preset[]) {
    await api.savePresets(next);
    presets = next;
  }

  async function savePreset(name: string) {
    try {
      const { container, video, audio } = snapshotOptions();
      await updatePresets([
        ...presets,
        {
          name: name.trim(),
          mode,
          container,
          video: { ...video, formatId: undefined },
          audio: { ...audio, formatId: undefined, tags: {} },
        },
      ]);
      message(t("saved"));
    } catch (error) {
      showError(asError(error));
    }
  }

  async function saveSettings(next: Settings) {
    try {
      const clean = {
        ...next,
        audioFolder: next.audioFolder || null,
        videoFolder: next.videoFolder || null,
      };
      await api.saveSettings(clean);
      settings = clean;
      if (!media) options = defaultOptions(mode, settings);
      message(t("saved"));
    } catch (error) {
      showError(asError(error));
    }
  }

  async function cycleTheme() {
    const theme =
      settings.theme === "dark" ? "light" : settings.theme === "light" ? "system" : "dark";
    try {
      const next = { ...settings, theme } as Settings;
      await api.saveSettings(next);
      settings = next;
    } catch (error) {
      showError(asError(error));
    }
  }

  async function jobAction(task: Task, action: string) {
    try {
      if (action === "open" || action === "reveal") await api.file(task.id, action === "reveal");
      else if (action === "details") detail = task.error ?? { code: "engine" };
      else if (action === "copy" && task.spec.source.kind === "remote") {
        await api.writeClipboard(task.spec.source.url);
        message(t("copied"));
      } else if (action === "up" || action === "down")
        await api.move(task.id, action === "up" ? -1 : 1);
      else if (action === "edit") {
        openQueue = false;
        const copy = { ...task.spec.options, conflict: "number" as const };
        if (task.spec.source.kind === "remote") {
          setView("download");
          raw = task.spec.source.url;
          await analyze(task.spec.source, copy);
        } else await loadLocal(task.spec.source.path, copy);
      } else await api.action(task.id, action);
    } catch (error) {
      showError(asError(error));
      if (view === "history") void refreshExisting();
    }
  }

  function handleKeys(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (detail) detail = null;
      else if (historyConfirm) historyConfirm = false;
      else if (openQueue) openQueue = false;
      else if (batchOpen && !batchLoading) batchOpen = false;
      else if (more) more = false;
      else if (loading) cancelAnalysis();
      else alert = null;
      return;
    }
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    const key = event.key.toLowerCase();
    const editing =
      event.target instanceof HTMLElement &&
      (["INPUT", "TEXTAREA", "SELECT"].includes(event.target.tagName) ||
        event.target.isContentEditable);
    if (key === "v" && !editing && (view === "download" || view === "convert")) {
      event.preventDefault();
      void paste();
    }
    const shortcuts: Record<string, () => void> = {
      l: () => void focusInput(),
      o: () => void openLocal(),
      h: () => setView("history"),
      j: () => (openQueue = !openQueue),
      ",": () => setView("settings"),
      enter: () => (media ? void create() : void analyzeLink()),
    };
    if (shortcuts[key]) {
      event.preventDefault();
      shortcuts[key]();
    }
  }
</script>

<svelte:window onkeydown={handleKeys} onfocus={checkClipboard} />

<div
  class="app-shell"
  data-theme={settings.theme}
  data-motion={settings.animations && visible}
  class:drag
>
  <aside class="sidebar" aria-label="nextgenY">
    <button type="button" class="brand" onclick={() => setView("download")}>
      <img src={mark} alt="" width="32" height="32" />
      <span>nextgen<span class="brand-y">Y</span></span>
    </button>
    <nav class="navigation" aria-label={t("available")}>
      {#each nav as entry}
        <button
          type="button"
          class:current={view === entry.view}
          aria-current={view === entry.view ? "page" : undefined}
          aria-label={t(entry.key)}
          onclick={() => setView(entry.view)}
        >
          <Icon name={entry.icon} size={19} /><span>{t(entry.key)}</span>
        </button>
      {/each}
    </nav>
    <div class="sidebar-bottom">
      <button
        type="button"
        class="nav-settings"
        class:current={view === "settings"}
        aria-current={view === "settings" ? "page" : undefined}
        aria-label={t("settings")}
        onclick={() => setView("settings")}
      >
        <Icon name="settings" size={19} /><span>{t("settings")}</span>
      </button>
      <button
        type="button"
        class="engine-status"
        title={t("components")}
        onclick={() => setView("settings")}
      >
        <span class:ok={ready} class:bad={ready === false}></span>
        <span>{t(ready == null ? "starting" : ready ? "engineReady" : "engineMissing")}</span>
        {#if version}<small>{version}</small>{/if}
      </button>
    </div>
  </aside>

  <div class="main-column">
    <header class="topbar">
      <button
        type="button"
        class="header-folder"
        title={settings.folder || t("saveFolder")}
        disabled={!settings.folder}
        onclick={() => openFolder(settings.folder)}
      >
        <Icon name="folder" size={17} /><span>{t("saveFolder")}</span>
      </button>
      <div class="toolbar">
        <button
          type="button"
          class="icon-button theme-button"
          title={t("theme") + " · " + t(settings.theme)}
          aria-label={t("theme")}
          onclick={cycleTheme}
        >
          <Icon
            name={settings.theme === "dark"
              ? "moon"
              : settings.theme === "light"
                ? "sun"
                : "monitor"}
            size={19}
          />
        </button>
        <div class="toolbar-rule"></div>
        <button
          type="button"
          class="download-widget"
          aria-expanded={openQueue}
          aria-label={t("downloads")}
          onclick={() => (openQueue = !openQueue)}
        >
          <span class="widget-label">
            <strong title={active[0]?.spec.title}>
              {active.length ? active[0].spec.options.name : t("downloads")}
            </strong>
            {#if active.length}
              <small>
                {active.length > 1 ? active.length + " · " : ""}{t(active[0].stage)}{active[0]
                  .stage === "downloading" && active[0].progress.speed
                  ? " · " + bytes(active[0].progress.speed, settings.language) + "/s"
                  : ""}{active[0].progress.eta != null ? " · " + time(active[0].progress.eta) : ""}
              </small>
            {/if}
          </span>
          <Wave
            ratio={progress}
            state={active.length ? "active" : feedback}
            animate={settings.animations && visible}
            label={t("downloads")}
          />
        </button>
      </div>
    </header>

    <main class="workspace" class:work-screen={view === "download" || view === "convert"}>
      {#if view === "download" || view === "convert"}
        <div class="page-heading">
          <h1>{t(view === "download" ? "title" : "localTitle")}</h1>
          <p>{t(view === "download" ? "intro" : "localIntro")}</p>
        </div>
        {#if view === "download"}
          <form
            class="source-form"
            onsubmit={(event) => {
              event.preventDefault();
              void analyzeLink();
            }}
            ondragover={(event) => event.preventDefault()}
            ondrop={handleDrop}
          >
            <div class="source-caption">
              <label for="source-url">{t("link")}</label>
              {#if hint}<span class="hint-source">
                  <span></span>{hint === "Yandex Music" ? t("yandexMusic") : hint}
                </span>{/if}
            </div>
            <div class="source-controls">
              <div class="url-bar">
                <Icon name="link" size={21} />
                <textarea
                  id="source-url"
                  rows={raw.includes("\n") ? 2 : 1}
                  placeholder={t("placeholder")}
                  spellcheck="false"
                  autocomplete="off"
                  value={raw}
                  bind:this={input}
                  oninput={(event) => inputValue(event.currentTarget.value)}
                  onpaste={selectLinks}
                  onkeydown={(event) => {
                    if (
                      event.key === "Enter" &&
                      !event.shiftKey &&
                      !event.ctrlKey &&
                      !event.metaKey
                    ) {
                      event.preventDefault();
                      void analyzeLink();
                    }
                  }}></textarea>
                {#if raw}
                  <button
                    type="button"
                    class="icon-button clear-link"
                    title={t("clear")}
                    aria-label={t("clear")}
                    onclick={clearSource}
                  >
                    <Icon name="close" size={17} />
                  </button>
                {/if}
                <button class="paste-button" type="button" onclick={paste}>
                  <Icon name="clipboard" size={17} /><span>{t("paste")}</span>
                </button>
              </div>
              {#if loading}
                <button type="button" class="secondary analyze-button" onclick={cancelAnalysis}>
                  <Icon name="close" size={18} />{t("cancel")}
                </button>
              {:else}
                <button type="submit" class="primary analyze-button">
                  <span>{t("analyze")}</span><Icon name="arrow-right" size={19} />
                </button>
              {/if}
            </div>
            <div class="source-foot">
              <span>{t("linkHint")}</span>
              <div class="source-actions">
                {#if batch.length > 1}
                  <button
                    type="button"
                    class="subtle small"
                    onclick={() => (batchOpen = !batchOpen)}
                  >
                    <Icon name="layers" size={15} />{t("batch")} · {batch.length}
                  </button>
                {/if}
                {#if hasPlaylist}
                  <button type="button" class="subtle small" onclick={openPlaylist}>
                    <Icon name="layers" size={15} />{t("playlist")}
                  </button>
                {/if}
                <button
                  type="button"
                  class="icon-button small"
                  title={t("more")}
                  aria-label={t("more")}
                  aria-expanded={more}
                  onclick={() => (more = !more)}
                >
                  <Icon name="more" size={18} />
                </button>
                {#if more}
                  <div class="small-menu">
                    <button type="button" onclick={importLinks}>
                      <Icon name="file" size={16} />{t("importLinks")}
                    </button>
                    <button type="button" onclick={openPlaylist} disabled={!validLinks.length}>
                      <Icon name="layers" size={16} />{t("playlist")}
                    </button>
                  </div>
                {/if}
              </div>
            </div>
          </form>
          {#if clipboardCandidate}
            <button
              class="clipboard-offer subtle"
              type="button"
              onclick={() => inputValue(clipboardCandidate, true)}
            >
              <Icon name="clipboard" size={16} />{t("trayOffer")}
              <Icon name="arrow-right" size={15} />
            </button>
          {/if}
        {:else if !media}
          <button type="button" class="local-drop" onclick={openLocal}>
            <span class="empty-symbol"><Icon name="folder" size={26} /></span>
            <strong>{t("localDrop")}</strong><span>
              {t("localAction")}
              <Icon name="arrow-right" size={16} />
            </span>
          </button>
        {:else}
          <button type="button" class="subtle local-change" onclick={openLocal}>
            <Icon name="folder" size={18} />{t("localAction")}
          </button>
        {/if}

        {#if loading}
          <div class="analysis-status" role="status">
            <span class="spinner"></span>{t(view === "convert" ? "probing" : "analyzing")}
          </div>
        {/if}
        {#if analysisError}
          <div class="inline-alert" role="alert">
            <Icon name="alert" size={18} /><span>
              {errorText(analysisError, settings.language)}
            </span>
            {#if analysisError.code === "playlist"}<button
                class="subtle small"
                type="button"
                onclick={openPlaylist}
              >
                {t("playlist")}
              </button>{/if}
            {#if analysisError.detail}<button
                class="subtle small"
                type="button"
                onclick={() => (detail = analysisError)}
              >
                {t("details")}
              </button>{/if}
          </div>
        {/if}
        {#if batchOpen && view === "download"}
          <section class="batch-panel" aria-label={t("batch")}>
            <div class="section-row">
              <h3>{batchLoading && !batch.length ? t("analyzePlaylist") : t("batch")}</h3>
              <div class="inline-group">
                <button
                  type="button"
                  class="subtle small"
                  onclick={() => batch.forEach((item) => (item.selected = true))}
                >
                  {t("chooseAll")}
                </button>
                <button
                  type="button"
                  class="subtle small"
                  onclick={() => batch.forEach((item) => (item.selected = false))}
                >
                  {t("deselectAll")}
                </button>
                <button
                  type="button"
                  class="icon-button"
                  title={t("close")}
                  aria-label={t("close")}
                  onclick={() => {
                    cancelBatch();
                    batchOpen = false;
                  }}
                >
                  <Icon name="close" size={17} />
                </button>
              </div>
            </div>
            <div class="batch-items">
              {#each batch as item (item.url)}
                <div>
                  <label>
                    <input type="checkbox" bind:checked={item.selected} /><span title={item.title}>
                      {item.title}
                    </span>
                  </label>
                  <button
                    type="button"
                    class="icon-button small"
                    aria-label={t("switch")}
                    title={t("switch")}
                    onclick={() => analyzeLink(item.url)}
                  >
                    <Icon name="arrow-right" size={16} />
                  </button>
                </div>
              {/each}
            </div>
            <div class="section-row">
              <small>{t("batchHint")}</small>
              {#if batchLoading}<button type="button" class="secondary small" onclick={cancelBatch}>
                  {t("cancel")}
                </button>
              {:else}<button
                  type="button"
                  class="primary small"
                  disabled={!selected.length}
                  onclick={createBatch}
                >
                  {t("addSelected")} · {selected.length}
                </button>{/if}
            </div>
          </section>
        {/if}

        {#if media?.trackUrl}
          {@const track = media}
          <section class="media-summary track-summary" aria-label={t("link")} aria-live="polite">
            <div class="media-info">
              {#if track.platform === "Spotify"}
                <img class="spotify-logo dark-background" src={spotifyWhite} alt="Spotify" />
                <img class="spotify-logo light-background" src={spotifyBlack} alt="Spotify" />
              {:else}
                <div class="source-name">
                  {track.platform === "Yandex Music" ? t("yandexMusic") : track.platform}
                </div>
              {/if}
              {#if track.title}<h2 title={track.title}>{track.title}</h2>{/if}
              {#if track.author}<p>{track.author}</p>{/if}
              {#if track.trackAudio}
                <div class="source-meta">
                  {t("trackAudioSource")}
                  {track.trackAudio.platform}{track.duration ? " · " + time(track.duration) : ""}
                </div>
              {:else if !track.title}
                <div class="source-meta">{t("trackDetailsUnavailable")}</div>
              {:else if !track.trackPreviewOnly}
                <div class="source-meta">{t("trackAudioUnavailable")}</div>
              {/if}
              {#if track.trackAudio?.title && track.trackAudio.title !== track.title}
                <p class="track-recording-name">{track.trackAudio.title}</p>
              {/if}
            </div>
            <div class="track-actions">
              <button class="secondary" type="button" onclick={() => openTrack(track.key)}>
                {t("openTrack")}<Icon name="arrow-right" size={18} />
              </button>
              {#if track.trackAudio}
                <button class="secondary" type="button" onclick={() => openTrack(track.key, true)}>
                  {t("openAudioSource")}<Icon name="arrow-right" size={18} />
                </button>
              {/if}
              {#if trackOriginal?.title && trackOriginal.author}
                <button
                  class="secondary"
                  type="button"
                  disabled={loading}
                  aria-expanded={trackVersionsOpen}
                  aria-controls="track-versions"
                  onclick={toggleTrackVersions}
                >
                  {t("otherVersions")}
                </button>
              {/if}
            </div>
            <div class="track-versions" id="track-versions" hidden={!trackVersionsOpen}>
              {#if trackRequestId}
                <p class="source-meta" role="status">{t("searchingVersions")}</p>
              {:else if trackVersions?.length}
                <ul>
                  {#each trackVersions as version (version.key)}
                    <li>
                      <div class="track-recording">
                        <strong>{version.trackAudio?.title || version.title}</strong>
                        <div class="source-meta">
                          {version.trackAudio?.platform} · {time(version.duration)}
                        </div>
                      </div>
                      <div class="track-actions">
                        <button
                          class="secondary"
                          type="button"
                          onclick={() => openTrack(version.key, true)}
                        >
                          {t("open")}
                        </button>
                        <button
                          class="secondary"
                          class:track-chosen={track.key === version.key}
                          type="button"
                          disabled={loading || createBusy}
                          aria-pressed={track.key === version.key}
                          onclick={() => chooseTrackVersion(version)}
                        >
                          {t("chooseVersion")}
                        </button>
                      </div>
                    </li>
                  {/each}
                </ul>
                {#if trackOriginal?.trackAudio}
                  {@const original = trackOriginal}
                  <button
                    class="secondary"
                    type="button"
                    disabled={loading || createBusy || track.key === original.key}
                    onclick={() => chooseTrackVersion(original)}
                  >
                    {t("automaticVersion")}
                  </button>
                {/if}
              {:else if trackVersions}
                <p class="source-meta" role="status">{t("noOtherVersions")}</p>
              {/if}
            </div>
          </section>
        {:else if media}
          <MediaSummary {media} image={preview} {t} language={settings.language} />
        {/if}

        {#if !trackMissingAudio && (view === "download" || media)}
          <nav class="mode-tabs" aria-label={t("target")}>
            {#each tabs as tab (tab.mode)}
              {#if media?.trackUrl ? tab.mode === "audio" || tab.mode === "clipVideo" : tab.mode !== "subtitle" || media?.subtitles.length}
                <button
                  type="button"
                  class:current={tabIsActive(tab.mode)}
                  aria-pressed={tabIsActive(tab.mode)}
                  disabled={!!media &&
                    !(
                      canUse(tab.mode, media) ||
                      (tab.mode === "thumbnail" && canUse("frame", media)) ||
                      (tab.mode === "clipVideo" && canUse("clipAudio", media))
                    )}
                  onclick={() => setMode(tab.mode)}
                >
                  <Icon name={tab.icon} size={18} /><span>{t(tab.mode)}</span>
                </button>
              {/if}
            {/each}
          </nav>
        {/if}

        {#if media && !trackMissingAudio}
          <Editor
            bind:options
            {media}
            {caps}
            {presets}
            {t}
            language={settings.language}
            busy={createBusy}
            {chooseFolder}
            openFolder={() => openFolder()}
            submit={create}
            {applyPreset}
            {savePreset}
            selectFrame={(index) => loadPreview(index)}
            previewStart={() => loadPreview(0, options.trim?.start)}
            switchMode={setMode}
          />
        {:else if !media && view === "download" && !loading}
          {#if settings.history && recent.length}
            <section class="recent">
              <div class="section-row">
                <h3>{t("recent")}</h3>
                <button class="subtle small" type="button" onclick={() => setView("history")}>
                  {t("seeHistory")}<Icon name="chevron" size={14} />
                </button>
              </div>
              {#each recent as task (task.id)}
                <TaskRow
                  {task}
                  {t}
                  language={settings.language}
                  action={jobAction}
                  image={poster(task)}
                />
              {/each}
            </section>
          {:else}
            <button class="local-entry" type="button" onclick={openLocal}>
              <span class="entry-icon"><Icon name="convert" size={22} /></span>
              <span class="entry-text">
                <strong>{t("localTitle")}</strong><small>{t("localIntro")}</small>
              </span>
              <kbd aria-label={t("shortcut")}>Ctrl O</kbd>
              <Icon name="chevron" size={18} />
            </button>
          {/if}
        {/if}
        {#if view === "download"}<ChannelCredit />{/if}
      {:else if view === "history"}
        <History
          tasks={queue.tasks}
          {t}
          language={settings.language}
          record={settings.history}
          {existing}
          action={jobAction}
          clear={() => (historyConfirm = true)}
          {poster}
        />
      {:else}
        <SettingsView
          {settings}
          {t}
          {version}
          {presets}
          save={saveSettings}
          savePresets={updatePresets}
          error={showError}
          notify={message}
          checkHardware={() => loadCaps(true)}
        />
      {/if}
    </main>
  </div>

  {#if openQueue}
    <button
      class="drawer-dismiss"
      type="button"
      tabindex="-1"
      aria-label={t("close")}
      onclick={() => (openQueue = false)}
    ></button>
    <QueuePanel
      {queue}
      {t}
      language={settings.language}
      resumable={settings.resume}
      action={jobAction}
      close={() => (openQueue = false)}
      setPaused={(paused) => void api.pause(paused).catch((error) => showError(asError(error)))}
      {poster}
    />
  {/if}
  {#if notice}
    {@const task = notice.task}
    <div class="toast" role="status">
      <Icon name="check" size={19} /><span>{notice.text}</span>
      {#if task}
        <button class="subtle small" type="button" onclick={() => jobAction(task, "open")}>
          {t("open")}
        </button>
        <button
          class="icon-button small"
          type="button"
          aria-label={t("showFolder")}
          title={t("showFolder")}
          onclick={() => jobAction(task, "reveal")}
        >
          <Icon name="folder" size={16} />
        </button>
      {/if}
      <button
        class="icon-button small"
        type="button"
        aria-label={t("close")}
        onclick={() => (notice = null)}
      >
        <Icon name="close" size={16} />
      </button>
    </div>
  {/if}
  {#if alert}
    <div class="toast toast-error" role="alert">
      <Icon name="alert" size={19} /><span>{errorText(alert, settings.language)}</span>
      {#if alert.detail}<button class="subtle small" type="button" onclick={() => (detail = alert)}>
          {t("details")}
        </button>{/if}
      <button
        class="icon-button small"
        type="button"
        aria-label={t("close")}
        onclick={() => (alert = null)}
      >
        <Icon name="close" size={16} />
      </button>
    </div>
  {/if}
  {#if detail || historyConfirm}
    <dialog
      use:showDialog
      onclose={() => {
        detail = null;
        historyConfirm = false;
      }}
      aria-label={t(detail ? "details" : "removeHistory")}
      class="modal"
    >
      <header>
        <h2>{t(detail ? "details" : "removeHistory")}</h2>
        <button
          type="button"
          class="icon-button"
          aria-label={t("close")}
          onclick={() => {
            detail = null;
            historyConfirm = false;
          }}
        >
          <Icon name="close" size={18} />
        </button>
      </header>
      {#if detail}
        {@const report = detail.detail ?? detail.code}
        <p>{errorText(detail, settings.language)}</p>
        <pre>{report}</pre>
        <footer>
          <button
            class="secondary"
            type="button"
            onclick={() =>
              void api
                .writeClipboard(report)
                .then(() => message(t("copied")))
                .catch((error) => showError(asError(error)))}
          >
            {t("detailsCopy")}
          </button>
        </footer>
      {:else}
        <p>{t("confirmClear")}</p>
        <footer>
          <button class="secondary" type="button" onclick={() => (historyConfirm = false)}>
            {t("cancel")}
          </button>
          <button
            class="primary"
            type="button"
            onclick={() => {
              historyConfirm = false;
              void api.clearHistory().catch((error) => showError(asError(error)));
            }}
          >
            {t("confirm")}
          </button>
        </footer>
      {/if}
    </dialog>
  {/if}
</div>
