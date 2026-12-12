<script lang="ts">
  import ChannelCredit from "./ChannelCredit.svelte";
  import Icon from "./Icon.svelte";
  import { api } from "../lib/api";
  import { asError } from "../lib/i18n";
  import type { Key, Translate } from "../lib/i18n";
  import type { AppError, ComponentStatus, Preset, Settings, UpdateInfo } from "../types";

  let {
    settings,
    t,
    version,
    presets,
    save,
    savePresets,
    error,
    notify,
    checkHardware,
  }: {
    settings: Settings;
    t: Translate;
    version: string;
    presets: Preset[];
    save: (settings: Settings) => Promise<void>;
    savePresets: (presets: Preset[]) => Promise<void>;
    error: (error: AppError) => void;
    notify: (message: string) => void;
    checkHardware: () => Promise<void>;
  } = $props();
  const sections = ["general", "performance", "privacy", "components", "presetCustom"] as const;
  let section = $state<(typeof sections)[number]>("general");
  let draft = $state<Settings | null>(null);
  let saving = $state(false);
  let working = $state(false);
  let status = $state<ComponentStatus[] | null>(null);
  let update = $state<UpdateInfo | null>(null);
  let rename = $state<number | null>(null);
  let name = $state("");
  let importText = $state("");
  let importOpen = $state(false);
  const toggles: [
    (
      | "animations"
      | "autoAnalyze"
      | "monitorClipboard"
      | "rememberOptions"
      | "notifications"
      | "tray"
    ),
    Key,
  ][] = [
    ["animations", "animations"],
    ["autoAnalyze", "autoAnalyze"],
    ["monitorClipboard", "clipboard"],
    ["rememberOptions", "rememberOptions"],
    ["notifications", "notifications"],
    ["tray", "tray"],
  ];
  const folders = ["folder", "videoFolder", "audioFolder"] as const;

  $effect(() => {
    draft = { ...settings };
  });
  $effect(() => {
    if (section === "components" && status === null) void components();
  });

  async function components() {
    try {
      status = await api.components();
    } catch (problem) {
      error(asError(problem));
    }
  }

  async function outputFolder(key: (typeof folders)[number]) {
    try {
      const path = await api.chooseFolder(draft?.[key] ?? undefined);
      if (path && draft) draft[key] = path;
    } catch (problem) {
      error(asError(problem));
    }
  }

  async function special(which: "desktop" | "downloads") {
    try {
      const path = await api.specialFolder(which);
      if (draft) draft.folder = path;
    } catch (problem) {
      error(asError(problem));
    }
  }

  async function run(operation: () => Promise<unknown>, message?: Key) {
    try {
      working = true;
      await operation();
      if (message) notify(t(message));
    } catch (problem) {
      error(asError(problem));
    } finally {
      working = false;
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!draft) return;
    try {
      saving = true;
      await save({ ...draft });
    } finally {
      saving = false;
    }
  }

  function importPresets() {
    void run(async () => {
      const fromFile: unknown = JSON.parse(importText);
      if (
        !Array.isArray(fromFile) ||
        !fromFile.every(
          (item) =>
            item &&
            typeof item.name === "string" &&
            typeof item.container === "string" &&
            ["video", "clipVideo", "audio", "clipAudio"].includes(item.mode) &&
            item.video &&
            item.audio,
        )
      ) {
        throw { code: "invalidOptions" };
      }
      await savePresets([...presets, ...(fromFile as Preset[])]);
      importText = "";
      importOpen = false;
    }, "saved");
  }
</script>

<div class="page-heading"><h1>{t("settings")}</h1></div>
<div class="settings-nav">
  {#each sections as name}
    <button
      class:current={section === name}
      aria-pressed={section === name}
      type="button"
      onclick={() => (section = name)}
    >
      {t(name)}
    </button>
  {/each}
</div>
{#if draft}
  <form class="settings-form" onsubmit={submit}>
    {#if section === "general"}
      <section class="settings-section">
        <h2>{t("general")}</h2>
        <div class="field-grid two">
          <label>
            {t("language")}<select bind:value={draft.language}>
              <option value="ru">Русский</option><option value="en">English</option>
            </select>
          </label>
          <label>
            {t("theme")}<select bind:value={draft.theme}>
              <option value="dark">{t("dark")}</option><option value="light">
                {t("light")}
              </option><option value="system">{t("system")}</option>
            </select>
          </label>
        </div>
        <div class="settings-toggles">
          {#each toggles as [key, label]}
            <label class="switch">
              <span>{t(label)}</span><input type="checkbox" bind:checked={draft[key]} /><span
                class="toggle-track"
              ></span>
            </label>
          {/each}
        </div>
      </section>
      <section class="settings-section">
        <h2>{t("storage")}</h2>
        {#each folders as key}
          <label class="setting-folder">
            {t(key === "folder" ? "saveFolder" : key)}
            <span class="input-pair">
              <input
                type="text"
                placeholder={t("default")}
                bind:value={draft[key]}
                required={key === "folder"}
              />
              <button type="button" class="secondary" onclick={() => outputFolder(key)}>
                <Icon name="folder" size={16} />{t("choose")}
              </button>
            </span>
          </label>
        {/each}
        <div class="inline-group">
          <button type="button" class="subtle small" onclick={() => special("downloads")}>
            {t("defaultFolder")}
          </button>
          <button type="button" class="subtle small" onclick={() => special("desktop")}>
            {t("desktop")}
          </button>
        </div>
        <label>
          {t("filenameTemplate")}<input maxlength="150" bind:value={draft.filenameTemplate} />
        </label>
        <small class="field-note">
          {"{title} · {author} · {resolution} · {fps} · {platform} · {date} · {id}"}
        </small>
      </section>
    {:else if section === "performance"}
      <section class="settings-section">
        <h2>{t("performance")}</h2>
        <div class="field-grid three">
          <label>
            {t("netSlots")}<input
              type="number"
              min="1"
              max="8"
              required
              bind:value={draft.downloads}
            />
          </label>
          <label>
            {t("encodeSlots")}<input
              type="number"
              min="1"
              max="4"
              required
              bind:value={draft.encodes}
            />
          </label>
          <label>
            {t("threads")}<input
              type="number"
              min="1"
              max="32"
              required
              bind:value={draft.threads}
            />
          </label>
          <label>
            {t("retryCount")}<input
              type="number"
              min="0"
              max="8"
              required
              bind:value={draft.retries}
            />
          </label>
          <label>
            {t("timeout")}<input
              type="number"
              min="5"
              max="120"
              required
              bind:value={draft.timeout}
            />
          </label>
          <label>
            {t("rateLimit")}<input
              type="number"
              min="1"
              max="1048576"
              placeholder={t("noLimit")}
              value={draft.rateLimit ? draft.rateLimit / 1024 : ""}
              oninput={(event) => {
                if (draft)
                  draft.rateLimit = event.currentTarget.value
                    ? Number(event.currentTarget.value) * 1024
                    : null;
              }}
            />
          </label>
        </div>
        <div class="settings-toggles">
          <label class="switch">
            <span>{t("partFiles")}</span><input type="checkbox" bind:checked={draft.resume} /><span
              class="toggle-track"
            ></span>
          </label>
        </div>
        <button
          type="button"
          class="secondary"
          disabled={working}
          onclick={() => run(checkHardware)}
        >
          <Icon name="chip" size={17} />{t("verifyHardware")}
        </button>
      </section>
    {:else if section === "privacy"}
      <section class="settings-section">
        <h2>{t("privacy")}</h2>
        <label class="switch">
          <span>{t("saveHistory")}</span><input type="checkbox" bind:checked={draft.history} /><span
            class="toggle-track"
          ></span>
        </label>
        <button
          type="button"
          class="secondary"
          disabled={working}
          onclick={() => run(api.clearCache, "done")}
        >
          {t("cache")}
        </button>
      </section>
      <section class="settings-section">
        <h2>{t("diagnostics")}</h2>
        <div class="inline-group wrap">
          <button
            type="button"
            class="secondary"
            disabled={working}
            onclick={() => run(() => api.diagnostics("open"))}
          >
            {t("openLogs")}
          </button>
          <button
            type="button"
            class="secondary"
            disabled={working}
            onclick={() => run(() => api.diagnostics("export"))}
          >
            {t("exportLogs")}
          </button>
          <button
            type="button"
            class="secondary"
            disabled={working}
            onclick={() => run(() => api.diagnostics("clear"), "done")}
          >
            {t("clearLogs")}
          </button>
        </div>
      </section>
    {:else if section === "components"}
      <section class="settings-section">
        <h2>{t("components")}</h2>
        <p>{t("componentsText")}</p>
        <div class="component-list">
          {#if status}
            {#each status as engine (engine.name)}
              <div>
                <span><Icon name="chip" size={16} />{engine.name}</span><strong
                  title={engine.source}
                >
                  {engine.version ?? t("absent")}
                </strong>
              </div>
            {/each}
          {:else}<small>{t("busy")}</small>{/if}
        </div>
        <div class="inline-group wrap">
          <button
            type="button"
            class="secondary"
            disabled={working}
            onclick={() => run(components)}
          >
            {t("refresh")}
          </button>
          <button
            type="button"
            class="secondary"
            disabled={working}
            onclick={() =>
              run(async () => {
                update = await api.checkUpdate();
              })}
          >
            {t("checkUpdates")}
          </button>
          <button
            type="button"
            class="secondary"
            disabled={working}
            onclick={() =>
              run(async () => {
                await api.restore();
                update = null;
                await components();
              })}
          >
            {t("restore")}
          </button>
        </div>
        {#if update}
          <div class="update-row">
            {#if update.latest > update.current}
              <span>{update.current} → {update.latest}</span>
              <button
                type="button"
                class="primary small"
                disabled={working}
                onclick={() =>
                  run(async () => {
                    update = await api.installUpdate();
                    await components();
                  })}
              >
                {t("installUpdate")}
              </button>
            {:else}<span>{t("upToDate")} · {update.current}</span>{/if}
          </div>
        {/if}
      </section>
      <section class="settings-section about">
        <h2>nextgenY <small>{version}</small></h2>
        <p>{t("license")}</p>
      </section>
    {:else}
      <section class="settings-section">
        <div class="section-row">
          <h2>{t("presetCustom")}</h2>
          <div class="inline-group">
            <button
              type="button"
              class="secondary small"
              onclick={() => (importOpen = !importOpen)}
            >
              {t("import")}
            </button>
            <button
              type="button"
              class="secondary small"
              disabled={!presets.length}
              onclick={() =>
                run(() => api.writeClipboard(JSON.stringify(presets, null, 2)), "copied")}
            >
              {t("export")}
            </button>
          </div>
        </div>
        {#if importOpen}
          <div class="preset-import">
            <textarea aria-label={t("import")} rows="5" placeholder="JSON" bind:value={importText}
            ></textarea>
            <button
              type="button"
              class="primary small"
              disabled={!importText.trim() || working}
              onclick={importPresets}
            >
              {t("import")}
            </button>
          </div>
        {/if}
        {#each presets as preset, index}
          <div class="preset-row">
            {#if rename === index}
              <input bind:value={name} aria-label={t("presetName")} maxlength="80" />
              <button
                type="button"
                class="secondary small"
                disabled={!name.trim()}
                onclick={() =>
                  run(async () => {
                    await savePresets(
                      presets.map((preset, position) =>
                        position === index ? { ...preset, name: name.trim() } : preset,
                      ),
                    );
                    rename = null;
                  })}
              >
                {t("save")}
              </button>
            {:else}
              <span>{preset.name} <small>{preset.container.toUpperCase()}</small></span>
              <button
                type="button"
                class="icon-button"
                title={t("rename")}
                aria-label={t("rename")}
                onclick={() => {
                  rename = index;
                  name = preset.name;
                }}
              >
                <Icon name="edit" size={17} />
              </button>
              <button
                type="button"
                class="icon-button"
                title={t("remove")}
                aria-label={t("remove")}
                onclick={() =>
                  run(() => savePresets(presets.filter((_, position) => position !== index)))}
              >
                <Icon name="trash" size={17} />
              </button>
            {/if}
          </div>
        {/each}
      </section>
    {/if}
    {#if section === "general" || section === "performance" || section === "privacy"}
      <div class="settings-footer">
        <button class="primary" type="submit" disabled={saving}>
          <Icon name="check" size={17} />{t("save")}
        </button>
      </div>
    {/if}
  </form>
{/if}

<ChannelCredit />
