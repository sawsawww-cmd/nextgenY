<script lang="ts">
  import Icon from "./Icon.svelte";
  import { activeStages, bytes, date, isAudio, isImage, shortCodec, time } from "../lib/format";
  import { errorText } from "../lib/i18n";
  import type { Translate } from "../lib/i18n";
  import type { Language, Task } from "../types";

  let {
    task,
    t,
    language,
    compact = false,
    missing = false,
    image,
    resumable = true,
    action,
  }: {
    task: Task;
    t: Translate;
    language: Language;
    compact?: boolean;
    missing?: boolean;
    image?: string;
    resumable?: boolean;
    action: (task: Task, action: string) => void;
  } = $props();

  const mode = $derived(task.spec.options.mode);
  const active = $derived(activeStages.includes(task.stage));
  const ratio = $derived(
    task.progress.ratio == null ? null : Math.max(0, Math.min(1, task.progress.ratio)),
  );
  const glyph = $derived(
    isAudio(mode) ? "audio" : isImage(mode) ? "image" : mode === "subtitle" ? "subtitles" : "video",
  );
  const meta = $derived(
    [
      task.output?.extension.toUpperCase() ??
        (task.spec.options.container === "source"
          ? null
          : task.spec.options.container.toUpperCase()),
      task.output?.height ? task.output.height + "p" : null,
      shortCodec(task.output?.videoCodec ?? task.output?.audioCodec),
      task.output?.bytes ? bytes(task.output.bytes, language) : null,
      compact ? null : date(task.updated, language),
    ].filter(Boolean),
  );
  const transfer = $derived(
    [
      task.progress.received != null
        ? bytes(task.progress.received, language) +
          (task.progress.total ? " / " + bytes(task.progress.total, language) : "")
        : null,
      task.progress.speed
        ? task.stage === "downloading"
          ? bytes(task.progress.speed, language) + "/s"
          : Number(task.progress.speed.toFixed(1)) + "×"
        : null,
      task.progress.eta != null ? time(task.progress.eta) : null,
    ].filter(Boolean),
  );
  let more = $state(false);
</script>

<article class="task-row" class:compact data-stage={task.stage}>
  <div class="task-thumb">
    {#if image}<img src={image} alt="" />{:else}<Icon name={glyph} size={20} />{/if}
  </div>
  <div class="task-main">
    <strong title={task.spec.title}>{task.spec.options.name || task.spec.title}</strong>
    <div class="task-meta">
      <span class={"task-status " + task.stage}>{missing ? t("fileMissing") : t(task.stage)}</span>
      {#if meta.length}<span>{meta.join(" · ")}</span>{/if}
    </div>
    {#if active && task.stage !== "pausing"}
      <div
        class="task-track"
        aria-label={t(task.stage)}
        role="progressbar"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={ratio === null ? undefined : Math.floor(ratio * 100)}
      >
        <div
          class:unknown={ratio === null}
          style:width={ratio == null ? "28%" : ratio * 100 + "%"}
        ></div>
      </div>
      {#if transfer.length || task.progress.note}
        <small class="transfer">
          {#if transfer.length}{transfer.join(" · ")}{/if}
          {#if task.progress.note === "fullSource" || task.progress.note === "range"}
            {transfer.length ? " · " : ""}{t(task.progress.note)}
          {/if}
        </small>
      {/if}
    {:else if task.error}
      <button class="error-text" type="button" onclick={() => action(task, "details")}>
        {errorText(task.error, language)}
      </button>
    {/if}
  </div>
  <div class="task-actions">
    {#if task.stage === "completed" && !missing}
      <button
        type="button"
        class="icon-button"
        title={t("open")}
        aria-label={t("open")}
        onclick={() => action(task, "open")}
      >
        <Icon name="play" size={17} />
      </button>
      <button
        type="button"
        class="icon-button"
        title={t("showFolder")}
        aria-label={t("showFolder")}
        onclick={() => action(task, "reveal")}
      >
        <Icon name="folder" size={18} />
      </button>
    {:else if active || task.stage === "queued"}
      {#if resumable && task.stage === "downloading" && task.spec.source.kind === "remote" && mode !== "subtitle" && mode !== "thumbnail"}
        <button
          type="button"
          class="icon-button"
          title={t("pause")}
          aria-label={t("pause")}
          onclick={() => action(task, "pause")}
        >
          <Icon name="pause" size={17} />
        </button>
      {/if}
      <button
        type="button"
        class="icon-button"
        title={t("cancel")}
        aria-label={t("cancel")}
        onclick={() => action(task, "cancel")}
      >
        <Icon name="close" size={17} />
      </button>
    {:else}
      <button
        type="button"
        class="icon-button"
        title={t(task.stage === "paused" || task.stage === "interrupted" ? "resume" : "retry")}
        aria-label={t(task.stage === "paused" || task.stage === "interrupted" ? "resume" : "retry")}
        onclick={() => action(task, "retry")}
      >
        <Icon
          name={task.stage === "paused" || task.stage === "interrupted" ? "play" : "retry"}
          size={17}
        />
      </button>
    {/if}
    {#if !active}
      <button
        type="button"
        class="icon-button"
        aria-expanded={more}
        title={t("more")}
        aria-label={t("more")}
        onclick={() => (more = !more)}
      >
        <Icon name="more" size={17} />
      </button>
      {#if more}
        <div class="small-menu">
          {#if task.stage === "queued"}
            <button
              type="button"
              onclick={() => {
                action(task, "up");
                more = false;
              }}
            >
              <Icon name="up" size={15} />{t("moveUp")}
            </button>
            <button
              type="button"
              onclick={() => {
                action(task, "down");
                more = false;
              }}
            >
              <Icon name="down" size={15} />{t("moveDown")}
            </button>
          {:else}
            <button
              type="button"
              onclick={() => {
                action(task, "edit");
                more = false;
              }}
            >
              <Icon name="edit" size={15} />{t("repeatOptions")}
            </button>
            {#if task.spec.source.kind === "remote"}
              <button
                type="button"
                onclick={() => {
                  action(task, "copy");
                  more = false;
                }}
              >
                <Icon name="link" size={15} />{t("copy")}
              </button>
            {/if}
            {#if task.stage === "completed"}
              <button
                type="button"
                onclick={() => {
                  action(task, "retry");
                  more = false;
                }}
              >
                <Icon name="retry" size={15} />{t("retry")}
              </button>
            {/if}
            <button
              type="button"
              onclick={() => {
                action(task, "remove");
                more = false;
              }}
            >
              <Icon name="trash" size={15} />{t("remove")}
            </button>
          {/if}
        </div>
      {/if}
    {/if}
  </div>
</article>
