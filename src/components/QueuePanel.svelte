<script lang="ts">
  import Icon from "./Icon.svelte";
  import TaskRow from "./TaskRow.svelte";
  import { activeStages } from "../lib/format";
  import type { Translate } from "../lib/i18n";
  import type { Language, Queue, Task } from "../types";

  let {
    queue,
    t,
    language,
    resumable,
    action,
    close,
    setPaused,
    poster,
  }: {
    queue: Queue;
    t: Translate;
    language: Language;
    resumable: boolean;
    action: (task: Task, action: string) => void;
    close: () => void;
    setPaused: (paused: boolean) => void;
    poster: (task: Task) => string | undefined;
  } = $props();
  const ordered = $derived(
    [...queue.tasks]
      .sort((left, right) => {
        const rank = (task: Task) =>
          activeStages.includes(task.stage)
            ? 0
            : task.stage === "queued"
              ? 1
              : task.stage === "paused" || task.stage === "interrupted"
                ? 2
                : 3;
        const group = rank(left) - rank(right);
        return (
          group || (rank(left) === 3 ? right.updated - left.updated : left.order - right.order)
        );
      })
      .slice(0, 48),
  );
</script>

<div class="drawer">
  <header class="drawer-head">
    <div>
      <h2>{t("downloads")}</h2>
      {#if queue.paused}<small>{t("queuePaused")}</small>{/if}
    </div>
    <button
      type="button"
      class="icon-button"
      title={t(queue.paused ? "resumeQueue" : "pauseQueue")}
      aria-label={t(queue.paused ? "resumeQueue" : "pauseQueue")}
      onclick={() => setPaused(!queue.paused)}
    >
      <Icon name={queue.paused ? "play" : "pause"} size={19} />
    </button>
    <button
      type="button"
      class="icon-button"
      title={t("close")}
      aria-label={t("close")}
      onclick={close}
    >
      <Icon name="close" size={19} />
    </button>
  </header>
  <div class="drawer-list">
    {#if ordered.length}
      {#each ordered as task (task.id)}
        <TaskRow {task} {t} {language} {action} {resumable} compact image={poster(task)} />
      {/each}
    {:else}
      <div class="small-empty">
        <Icon name="download" size={27} /><strong>{t("noJobs")}</strong>
        <p>{t("noJobsHint")}</p>
      </div>
    {/if}
  </div>
</div>
