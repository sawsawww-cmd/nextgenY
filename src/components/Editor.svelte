<script lang="ts">
  import Icon from "./Icon.svelte";
  import Timeline from "./Timeline.svelte";
  import {
    audioLabel,
    bytes,
    cleanName,
    extension,
    isAudio,
    isClip,
    isImage,
    isVideo,
    qualityLabel,
  } from "../lib/format";
  import type { Key, Translate } from "../lib/i18n";
  import type { Capabilities, Language, MediaInfo, Mode, Options, Preset, Tags } from "../types";

  let {
    options = $bindable(),
    media,
    caps,
    presets,
    t,
    language,
    busy,
    chooseFolder,
    openFolder,
    submit,
    applyPreset,
    savePreset,
    selectFrame,
    previewStart,
    switchMode,
  }: {
    options: Options;
    media: MediaInfo;
    caps: Capabilities | null;
    presets: Preset[];
    t: Translate;
    language: Language;
    busy: boolean;
    chooseFolder: () => void;
    openFolder: () => void;
    submit: () => void;
    applyPreset: (preset: string) => void;
    savePreset: (name: string) => void;
    selectFrame: (index: number) => void;
    previewStart: () => void;
    switchMode: (mode: Mode) => void;
  } = $props();

  const codecs = [
    ["h264", "H.264 / AVC", "libx264"],
    ["hevc", "H.265 / HEVC", "libx265"],
    ["av1", "AV1", "libaom-av1"],
    ["vp8", "VP8", "libvpx"],
    ["vp9", "VP9", "libvpx-vp9"],
    ["mpeg4", "MPEG-4", "mpeg4"],
    ["prores", "ProRes", "prores_ks"],
    ["ffv1", "FFV1", "ffv1"],
  ];
  const audioFormats = [
    ["source", null],
    ["mp3", "libmp3lame"],
    ["flac", "flac"],
    ["wav", "pcm_s16le"],
    ["aac", "aac"],
    ["m4a", "aac"],
    ["opus", "libopus"],
    ["ogg", "libvorbis"],
    ["alac", "alac"],
  ] as const;
  const tags: [keyof Tags, Key][] = [
    ["title", "trackTitle"],
    ["artist", "artist"],
    ["album", "album"],
    ["date", "year"],
    ["genre", "genre"],
    ["track", "track"],
    ["comment", "comment"],
  ];
  const commonFPS = [23.976, 24, 25, 29.97, 30, 48, 50, 59.94, 60, 90, 120, 144, 165, 240];
  const video = $derived(isVideo(options.mode));
  const audio = $derived(isAudio(options.mode));
  const clip = $derived(isClip(options.mode));
  const image = $derived(isImage(options.mode));
  const remote = $derived(media.source.kind === "remote");
  const inputVideo = $derived(media.formats.filter((format) => !!format.videoCodec));
  const inputAudio = $derived(media.formats.filter((format) => !!format.audioCodec));
  const selectedVideo = $derived(
    inputVideo.find((item) => item.id === options.video.formatId) ?? inputVideo[0],
  );
  const selectedAudio = $derived(
    inputAudio.find((item) => item.id === options.audio.formatId) ??
      inputAudio.find((item) => !item.videoCodec) ??
      inputAudio[0],
  );
  const ext = $derived(extension(options, media));
  const filename = $derived(cleanName(options.name || media.title, ext) + (ext ? "." + ext : ""));
  const lossy = $derived(!["flac", "wav", "alac"].includes(options.container));
  const fpsCustom = $derived(
    options.video.fps !== undefined && !commonFPS.includes(options.video.fps),
  );
  const explicitRate = $derived((options.video.bitrate ?? 0) + (options.audio.bitrate ?? 0));
  const estimatedSize = $derived.by(() => {
    const duration = clip && options.trim ? options.trim.end - options.trim.start : media.duration;
    if (image || options.mode === "subtitle") return null;
    if (duration && explicitRate > 0) {
      const defaultAudioRate =
        video && selectedAudio && !options.audio.bitrate ? (selectedAudio.audioBitrate ?? 128) : 0;
      const defaultVideoRate = video && !options.video.bitrate ? (selectedVideo?.bitrate ?? 0) : 0;
      return duration * (explicitRate + defaultAudioRate + defaultVideoRate) * 125;
    }
    if (
      video &&
      !clip &&
      !options.video.codec &&
      !options.video.width &&
      !options.video.height &&
      !options.video.fps
    ) {
      if (selectedVideo?.bytes && selectedVideo.audioCodec) return selectedVideo.bytes;
      if (selectedVideo?.bytes && selectedAudio?.bytes)
        return selectedVideo.bytes + selectedAudio.bytes;
    }
    return null;
  });
  let presetName = $state("");
  let showingPreset = $state(false);
  let manualFPS = $state(false);
  const encode = (name: string | null) => name == null || caps?.encoders.includes(name) === true;

  function updateFps(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    manualFPS = value === "custom";
    if (manualFPS) return;
    options.video.fps = value === "source" ? undefined : Number(value);
    if (value === "source") options.video.interpolate = false;
  }

  function changeContainer(event: Event) {
    options.container = (event.currentTarget as HTMLSelectElement).value;
    if (!lossy) options.audio.bitrate = undefined;
    if (!["mp3", "flac", "m4a", "alac"].includes(options.container)) options.audio.cover = false;
  }

  function changeSubtitle(event: Event) {
    const item = media.subtitles[Number((event.currentTarget as HTMLSelectElement).value)];
    if (item)
      options.subtitle = {
        ...options.subtitle,
        language: item.language,
        automatic: item.automatic,
      };
  }
</script>

<form
  class="editor"
  onsubmit={(event) => {
    event.preventDefault();
    submit();
  }}
>
  {#if clip}
    <div class="mode-choice">
      <button
        type="button"
        class:active={options.mode === "clipVideo"}
        disabled={!inputVideo.length}
        onclick={() => switchMode("clipVideo")}
      >
        <Icon name="video" size={15} />
        {t("video")}
      </button>
      <button
        type="button"
        class:active={options.mode === "clipAudio"}
        disabled={!inputAudio.length}
        onclick={() => switchMode("clipAudio")}
      >
        <Icon name="audio" size={15} />
        {t("audio")}
      </button>
    </div>
    {#if media.duration && options.trim}
      <Timeline
        max={media.duration}
        trim={options.trim}
        {t}
        preview={!remote && inputVideo.length ? previewStart : undefined}
      />
    {/if}
    {#if options.trim}
      <div class="inline-group">
        <label class="plain-check">
          <input type="checkbox" bind:checked={options.trim.fast} />{t("fast")}
        </label>
        <small>{options.trim.fast ? t("fastHint") : t("preciseHint")}</small>
      </div>
      {#if remote && options.trim.fast}
        <label class="plain-check compact">
          <input type="checkbox" bind:checked={options.trim.partial} />{t("partial")}
        </label>
      {/if}
    {/if}
  {/if}

  {#if image}
    <div class="mode-choice">
      <button
        type="button"
        class:active={options.mode === "thumbnail"}
        disabled={!media.thumbnails.length}
        onclick={() => switchMode("thumbnail")}
      >
        <Icon name="image" size={15} />
        {t("thumbnail")}
      </button>
      <button
        type="button"
        class:active={options.mode === "frame"}
        disabled={!inputVideo.length}
        onclick={() => switchMode("frame")}
      >
        <Icon name="video" size={15} />
        {t("frame")}
      </button>
    </div>
  {/if}

  <div class="section-row">
    <h3>{t("target")}</h3>
    {#if video || audio}
      <div class="preset-controls">
        <select
          aria-label={t("preset")}
          value=""
          onchange={(event) => {
            applyPreset(event.currentTarget.value);
            event.currentTarget.value = "";
          }}
        >
          <option value="">{t("preset")}</option>
          {#if video}
            <option value="best">{t("presetMax")}</option><option value="compat">
              {t("presetCompatible")}
            </option>
            <option value="4k">{t("preset4k")}</option><option value="small">
              {t("presetSmall")}
            </option>
            {#if media.duration}<option value="discord">{t("presetDiscord")}</option>{/if}
          {:else}
            <option value="audio">{t("presetAudio")}</option><option value="original">
              {t("original")}
            </option>
          {/if}
          {#each presets as preset, index}
            {#if (video && isVideo(preset.mode)) || (audio && isAudio(preset.mode))}
              <option value={"saved:" + index}>{preset.name}</option>
            {/if}
          {/each}
        </select>
        <button
          type="button"
          class="icon-button bordered"
          title={t("presetSave")}
          aria-label={t("presetSave")}
          onclick={() => (showingPreset = !showingPreset)}
        >
          <Icon name="plus" size={17} />
        </button>
      </div>
    {/if}
  </div>
  {#if showingPreset}
    <div class="input-pair preset-name">
      <input
        aria-label={t("presetName")}
        placeholder={t("presetName")}
        maxlength="80"
        bind:value={presetName}
      />
      <button
        type="button"
        class="secondary small"
        disabled={!presetName.trim()}
        onclick={() => {
          savePreset(presetName);
          presetName = "";
          showingPreset = false;
        }}
      >
        {t("save")}
      </button>
    </div>
  {/if}

  {#if video}
    <div class="field-grid four">
      <label>
        {t("quality")}
        <select bind:value={options.video.formatId}>
          <option value={undefined}>{t("best")}</option>
          {#each inputVideo as item (item.id)}<option value={item.id}>
              {qualityLabel(item, language)}
            </option>{/each}
        </select>
      </label>
      <label>
        {t("fps")}
        <select
          value={fpsCustom || manualFPS ? "custom" : (options.video.fps ?? "source")}
          onchange={updateFps}
        >
          <option value="source">
            {t("original")}{selectedVideo?.fps ? " · " + Number(selectedVideo.fps.toFixed(3)) : ""}
          </option>
          {#each commonFPS as value}<option {value}>{value} {t("fpsShort")}</option>{/each}
          <option value="custom">{t("custom")}</option>
        </select>
      </label>
      <label>
        {t("container")}
        <select bind:value={options.container}>
          {#each ["mkv", "mp4", "webm", "mov", "avi", "ts"] as ext}<option value={ext}>
              {ext.toUpperCase()}
            </option>{/each}
        </select>
      </label>
      <label>
        {t("videoCodec")}
        <select bind:value={options.video.codec}>
          <option value={undefined}>{t("original")}</option>
          {#each codecs as [name, title, encoder]}
            {#if encode(encoder)}<option value={name}>{title}</option>{/if}
          {/each}
        </select>
      </label>
    </div>
    {#if fpsCustom || manualFPS}
      <label class="compact-field">
        {t("fps")}<input
          type="number"
          min="1"
          max="240"
          step=".001"
          bind:value={options.video.fps}
        />
      </label>
    {/if}
    {#if options.video.fps}
      <small class="field-note">{t("fpsHint")}</small>
    {/if}
  {:else if audio}
    <div class="field-grid three">
      <label>
        {t("tracks")}
        <select bind:value={options.audio.formatId}>
          <option value={undefined}>{t("best")}</option>
          {#each inputAudio as item (item.id)}<option value={item.id}>
              {audioLabel(item)}
            </option>{/each}
        </select>
      </label>
      <label>
        {t("container")}
        <select value={options.container} onchange={changeContainer}>
          {#each audioFormats as [id, encoder]}
            {#if encode(encoder)}<option value={id}>
                {id === "source" ? t("formatSource") : id.toUpperCase()}
              </option>{/if}
          {/each}
        </select>
      </label>
      {#if lossy}
        <label>
          {t("audioRate")}
          <input
            type="number"
            list="audio-rates"
            min="8"
            max="1500"
            step="1"
            placeholder={t("automatic")}
            bind:value={options.audio.bitrate}
          />
          <datalist id="audio-rates">
            {#each [64, 96, 128, 160, 192, 256, 320] as rate}<option value={rate}></option>{/each}
          </datalist>
        </label>
      {/if}
    </div>
  {:else if image}
    <div class="field-grid three">
      {#if options.mode === "thumbnail"}
        <label>
          {t("artwork")}
          <select
            bind:value={options.image.index}
            onchange={(event) => selectFrame(event.currentTarget.selectedIndex)}
          >
            {#each media.thumbnails as thumb, index}
              <option value={index}>
                {thumb.width && thumb.height
                  ? thumb.width + " × " + thumb.height
                  : t("thumbnail") + " " + (index + 1)}
              </option>
            {/each}
          </select>
        </label>
      {:else}
        <label>
          {t("frameAt")}<input
            type="number"
            min="0"
            max={media.duration ?? undefined}
            step=".001"
            bind:value={options.image.time}
          />
        </label>
      {/if}
      <label>
        {t("container")}
        <select
          bind:value={options.container}
          onchange={(event) => {
            if (event.currentTarget.value === "source") {
              options.image.width = undefined;
              options.image.height = undefined;
              options.image.quality = undefined;
            }
          }}
        >
          {#if options.mode === "thumbnail"}<option value="source">{t("formatSource")}</option>{/if}
          {#if encode("mjpeg")}<option value="jpg">JPEG</option>{/if}
          {#if encode("png")}<option value="png">PNG</option>{/if}
          {#if encode("libwebp")}<option value="webp">WebP</option>{/if}
          {#if encode("libaom-av1")}<option value="avif">AVIF</option>{/if}
        </select>
      </label>
      {#if options.container === "jpg" || options.container === "webp"}
        <label>
          {t("imageQuality")}<input
            type="number"
            min="1"
            max="100"
            placeholder="90"
            bind:value={options.image.quality}
          />
        </label>
      {/if}
    </div>
  {:else if options.mode === "subtitle"}
    <div class="field-grid two">
      <label>
        {t("subtitle")}
        <select
          value={media.subtitles.findIndex(
            (item) =>
              item.language === options.subtitle.language &&
              item.automatic === options.subtitle.automatic,
          )}
          onchange={changeSubtitle}
        >
          {#each media.subtitles as subtitle, index}
            <option value={index}>
              {subtitle.name ?? subtitle.language} · {t(subtitle.automatic ? "autoSub" : "author")}
            </option>
          {/each}
        </select>
      </label>
      <label>
        {t("container")}<select bind:value={options.container}>
          <option value="srt">SRT</option><option value="vtt">VTT</option><option value="ass">
            ASS
          </option>
        </select>
      </label>
    </div>
  {/if}

  {#if video || audio || (image && options.container !== "source")}
    <details class="advanced">
      <summary>
        <Icon name="settings" size={16} /><span>{t("extended")}</span><Icon name="down" size={15} />
      </summary>
      <div class="details-body">
        {#if video}
          <div class="field-grid three">
            <label>
              {t("width")}<input
                type="number"
                min="16"
                max="8192"
                placeholder={t("original")}
                bind:value={options.video.width}
              />
            </label>
            <label>
              {t("height")}<input
                type="number"
                list="video-heights"
                min="16"
                max="8192"
                placeholder={t("original")}
                bind:value={options.video.height}
              />
              <datalist id="video-heights">
                {#each [144, 240, 360, 480, 720, 1080, 1440, 2160, 4320] as height}<option
                    value={height}
                  ></option>{/each}
              </datalist>
            </label>
            <label>
              {t("rate")}<input
                type="number"
                list="video-rates"
                min="64"
                max="200000"
                placeholder={t("automatic")}
                disabled={options.video.maxSizeMib !== undefined}
                bind:value={options.video.bitrate}
              />
              <datalist id="video-rates">
                {#each [500, 1000, 2000, 4000, 6000, 8000, 10000, 15000, 20000, 30000, 50000, 100000] as rate}<option
                    value={rate}
                  ></option>{/each}
              </datalist>
            </label>
            <label>
              {t("rateControl")}
              <select
                bind:value={options.video.rateControl}
                disabled={options.video.maxSizeMib !== undefined}
              >
                <option value={undefined}>{t("automatic")}</option><option value="cbr">
                  CBR
                </option><option value="vbr">VBR</option><option value="quality">CRF</option>
              </select>
            </label>
            {#if options.video.rateControl === "quality"}
              <label>
                CRF<input
                  type="number"
                  min="0"
                  max="51"
                  placeholder="23"
                  bind:value={options.video.quality}
                />
              </label>
            {/if}
            <label>
              {t("encodeSpeed")}
              <select bind:value={options.video.speed}>
                <option value={undefined}>{t("default")}</option>
                {#each ["veryfast", "fast", "medium", "slow"] as speed}<option value={speed}>
                    {speed}
                  </option>{/each}
              </select>
            </label>
            <label>
              {t("hardware")}
              <select bind:value={options.video.hardware}>
                <option value={undefined}>{t("automatic")}</option><option value="cpu">CPU</option>
                {#each [["nvenc", "NVIDIA"], ["qsv", "Intel"], ["amf", "AMD"]] as [id, title]}
                  {#if caps?.hardware.some((encoder) => encoder.endsWith("_" + id))}<option
                      value={id}
                    >
                      {title}
                    </option>{/if}
                {/each}
              </select>
            </label>
            {#if inputAudio.length}
              <label>
                {t("audioCodec")}
                <select bind:value={options.audio.codec}>
                  <option value={undefined}>{t("original")}</option>
                  {#each [["aac", "AAC", "aac"], ["opus", "Opus", "libopus"], ["mp3", "MP3", "libmp3lame"], ["vorbis", "Vorbis", "libvorbis"]] as [id, label, encoder]}
                    {#if encode(encoder)}<option value={id}>{label}</option>{/if}
                  {/each}
                </select>
              </label>
            {/if}
            {#if media.duration}
              <label>
                {t("maxSize")}<input
                  type="number"
                  min="0.5"
                  max="8192"
                  step="any"
                  placeholder={t("noLimit")}
                  bind:value={options.video.maxSizeMib}
                />
              </label>
            {/if}
            {#if options.mode === "video" && media.subtitles.length}
              <label>
                {t("subtitle")}<select bind:value={options.subtitle.application}>
                  <option value={undefined}>{t("noSubtitles")}</option>
                  <option value="embed">{t("embedSubtitle")}</option>
                  {#if caps?.burnSubtitles}<option value="burn">{t("burnSubtitle")}</option>{/if}
                </select>
              </label>
              {#if options.subtitle.application}
                <label>
                  {t("tracks")}<select
                    value={media.subtitles.findIndex(
                      (item) =>
                        item.language === options.subtitle.language &&
                        item.automatic === options.subtitle.automatic,
                    )}
                    onchange={changeSubtitle}
                  >
                    {#each media.subtitles as subtitle, index}
                      <option value={index}>
                        {subtitle.name ?? subtitle.language} · {t(
                          subtitle.automatic ? "autoSub" : "author",
                        )}
                      </option>
                    {/each}
                  </select>
                </label>
              {/if}
            {/if}
          </div>
          {#if options.video.fps && caps?.frameInterpolation}
            <label class="plain-check">
              <input type="checkbox" bind:checked={options.video.interpolate} />
              {t("interpolate")} · {t("interpolateHint")}
            </label>
          {/if}
          {#if caps?.toneMapping && selectedVideo?.dynamicRange && selectedVideo.dynamicRange !== "SDR"}
            <label class="plain-check">
              <input type="checkbox" bind:checked={options.video.toneMap} />
              {t("hdr")}
            </label>
          {/if}
        {:else if audio}
          <div class="field-grid three">
            <label>
              {t("sample")}<input
                type="number"
                list="sample-rates"
                min="8000"
                max="192000"
                placeholder={t("original")}
                bind:value={options.audio.sampleRate}
              />
              <datalist id="sample-rates">
                {#each [22050, 44100, 48000, 88200, 96000, 192000] as rate}<option value={rate}
                  ></option>{/each}
              </datalist>
            </label>
            <label>
              {t("channels")}<select bind:value={options.audio.channels}>
                <option value={undefined}>{t("original")}</option><option value={1}>
                  Mono
                </option><option value={2}>Stereo</option><option value={6}>5.1</option>
              </select>
            </label>
          </div>
          <div class="options-toggles">
            <label class="plain-check">
              <input type="checkbox" bind:checked={options.audio.normalize} />{t("normalize")}
            </label>
            {#if media.thumbnails.length && ["mp3", "flac", "m4a", "alac"].includes(options.container)}
              <label class="plain-check">
                <input type="checkbox" bind:checked={options.audio.cover} />{t("cover")}
              </label>
            {/if}
          </div>
          <div class="field-grid three">
            {#each tags as [key, label]}
              <label>
                {t(label)}<input type="text" maxlength="120" bind:value={options.audio.tags[key]} />
              </label>
            {/each}
          </div>
        {:else if image && options.container !== "source"}
          <div class="field-grid two">
            <label>
              {t("width")}<input
                type="number"
                min="16"
                max="8192"
                placeholder={t("original")}
                bind:value={options.image.width}
              />
            </label>
            <label>
              {t("height")}<input
                type="number"
                min="16"
                max="8192"
                placeholder={t("original")}
                bind:value={options.image.height}
              />
            </label>
          </div>
        {/if}
      </div>
    </details>
  {/if}

  <section class="destination" aria-label={t("naming")}>
    <div class="field-grid two">
      <label>
        {t("fileName")}<input
          type="text"
          placeholder={t("filenameHint")}
          maxlength="240"
          bind:value={options.name}
        />
      </label>
      <label>
        {t("saveFolder")}
        <span class="input-pair folder-field">
          <input type="text" title={options.folder} bind:value={options.folder} required />
          <button type="button" class="secondary" title={t("choose")} onclick={chooseFolder}>
            <Icon name="folder" size={16} /><span>{t("choose")}</span>
          </button>
        </span>
      </label>
    </div>
    <div class="output-actions">
      <span class="output-name" title={filename}><Icon name="file" size={16} />{filename}</span>
      <button
        type="button"
        class="icon-button"
        title={t("openFolder")}
        aria-label={t("openFolder")}
        onclick={openFolder}
      >
        <Icon name="external" size={16} />
      </button>
      <select aria-label={t("conflict")} title={t("conflict")} bind:value={options.conflict}>
        <option value="number">{t("number")}</option><option value="refuse">
          {t("refuse")}
        </option><option value="replace">{t("replace")}</option>
      </select>
    </div>
  </section>
  <div class="editor-footer">
    <div class="size-note">
      {#if options.video.maxSizeMib}{t("maximum")}
        <strong>{bytes(options.video.maxSizeMib * 1048576, language)}</strong>
      {:else if estimatedSize != null}{t("estimate")}
        <strong>≈ {bytes(estimatedSize, language)}</strong>{/if}
    </div>
    <button
      type="submit"
      class="primary"
      disabled={busy || (media.live && !image && options.mode !== "subtitle")}
    >
      <Icon name={media.source.kind === "local" ? "convert" : "download"} size={19} />
      {busy
        ? t("queueAdd")
        : t(
            media.source.kind === "local"
              ? "actionConvert"
              : clip
                ? "actionClip"
                : video
                  ? "actionVideo"
                  : audio
                    ? "actionAudio"
                    : options.mode === "frame"
                      ? "actionFrame"
                      : options.mode === "subtitle"
                        ? "actionSubtitle"
                        : "actionThumb",
          )}
    </button>
  </div>
</form>
