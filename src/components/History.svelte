<script lang="ts">
  import Icon from "./Icon.svelte";
  import TaskRow from "./TaskRow.svelte";
  import { isAudio, isHistory, isImage, isVideo } from "../lib/format";
  import type { Translate } from "../lib/i18n";
  import type { Language, Task } from "../types";

  let {
    tasks,
    t,
    language,
    record,
    existing,
    action,
    clear,
    poster,
  }: {
    tasks: Task[];
    t: Translate;
    language: Language;
    record: boolean;
    existing: Set<string> | null;
    action: (task: Task, action: string) => void;
    clear: () => void;
    poster: (task: Task) => string | undefined;
  } = $props();
  let text = $state("");
  let kind = $state("all");
  let statusFilter = $state("all");
  let platform = $state("all");
  let sort = $state("date");
  const complete = $derived(tasks.filter(isHistory));
  const platforms = $derived([...new Set(complete.map((task) => task.spec.platform))].sort());
  const visible = $derived(
    complete
      .filter((task) => {
        const mode = task.spec.options.mode;
        const matched =
          kind === "all" ||
          (kind === "video" && isVideo(mode)) ||
          (kind === "audio" && isAudio(mode)) ||
          (kind === "thumbnail" && isImage(mode)) ||
          (kind === "subtitle" && mode === "subtitle");
        const matchesText = (
          task.spec.title +
          " " +
          task.spec.options.name +
          " " +
          task.spec.platform
        )
          .toLocaleLowerCase(language)
          .includes(text.trim().toLocaleLowerCase(language));
        return (
          matched &&
          matchesText &&
          (platform === "all" || platform === task.spec.platform) &&
          (statusFilter === "all" || statusFilter === task.stage)
        );
      })
      .sort((left, right) =>
        sort === "size"
          ? (right.output?.bytes ?? 0) - (left.output?.bytes ?? 0)
          : right.updated - left.updated,
      ),
  );
</script>

<div class="page-heading line-heading">
  <h1>{t("history")}</h1>
  {#if complete.length && record}
    <button type="button" class="secondary" onclick={clear}>
      <Icon name="trash" size={17} />
      {t("removeHistory")}
    </button>
  {/if}
</div>
{#if record && complete.length}
  <div class="history-tools">
    <label class="search-field">
      <Icon name="search" size={17} /><input
        type="search"
        aria-label={t("search")}
        placeholder={t("search")}
        bind:value={text}
      />
    </label>
    <select bind:value={kind} aria-label={t("format")}>
      <option value="all">{t("all")}</option><option value="video">{t("video")}</option><option
        value="audio"
      >
        {t("audio")}
      </option>
      <option value="thumbnail">{t("thumbnail")}</option><option value="subtitle">
        {t("subtitle")}
      </option>
    </select>
    <select bind:value={statusFilter} aria-label={t("status")}>
      <option value="all">{t("all")}</option><option value="completed">
        {t("completed")}
      </option><option value="failed">{t("failed")}</option>
      <option value="cancelled">{t("cancelled")}</option>
    </select>
    <select bind:value={platform} aria-label={t("available")}>
      <option value="all">{t("available")}</option>
      {#each platforms as source}<option value={source}>
          {source === "Local" ? t("localName") : source}
        </option>{/each}
    </select>
    <select bind:value={sort} aria-label={t("date")}>
      <option value="date">{t("byDate")}</option><option value="size">{t("bySize")}</option>
    </select>
  </div>
  <div class="history-list">
    {#each visible as task (task.id)}
      <TaskRow
        {task}
        {t}
        {language}
        {action}
        image={poster(task)}
        missing={!!task.output && existing !== null && !existing.has(task.id)}
      />
    {:else}
      <div class="small-empty">
        <Icon name="search" size={25} /><strong>{t("noResults")}</strong>
      </div>
    {/each}
  </div>
{:else}
  <div class="small-empty history-empty">
    <Icon name="history" size={30} /><strong>{t(record ? "emptyHistory" : "noHistory")}</strong>
  </div>
{/if}
