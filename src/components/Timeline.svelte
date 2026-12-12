<script lang="ts">
  import type { Translate } from "../lib/i18n";
  import { parseTime, time } from "../lib/format";
  import type { Trim } from "../types";

  let { max, trim, t, preview }: { max: number; trim: Trim; t: Translate; preview?: () => void } =
    $props();
  let rail: HTMLElement;
  let startText = $state("");
  let endText = $state("");
  let typing = $state<"start" | "end" | null>(null);
  let drag: { x: number; start: number; end: number } | null = null;
  const minimum = 0.001;
  const startPercent = $derived(max > 0 ? (trim.start / max) * 100 : 0);
  const endPercent = $derived(max > 0 ? (trim.end / max) * 100 : 100);

  $effect(() => {
    if (typing !== "start") startText = time(trim.start, true);
    if (typing !== "end") endText = time(trim.end, true);
  });

  function useText(which: "start" | "end", value: string) {
    const parsed = parseTime(value);
    if (parsed === undefined || parsed > max) return;
    if (which === "start" && parsed < trim.end) trim.start = parsed;
    if (which === "end" && parsed > trim.start) trim.end = parsed;
  }

  function slide(which: "start" | "end", event: Event) {
    const value = Number((event.currentTarget as HTMLInputElement).value);
    if (which === "start") trim.start = Math.min(value, trim.end - minimum);
    else trim.end = Math.max(value, trim.start + minimum);
  }

  function shift(start: number, end: number, delta: number) {
    const offset = Math.max(-start, Math.min(max - end, delta));
    trim.start = Math.round((start + offset) * 1000) / 1000;
    trim.end = Math.round((end + offset) * 1000) / 1000;
  }

  function dragStart(event: PointerEvent) {
    if (event.button !== 0) return;
    drag = { x: event.clientX, start: trim.start, end: trim.end };
    (event.currentTarget as HTMLButtonElement).setPointerCapture(event.pointerId);
  }

  function dragMove(event: PointerEvent) {
    if (!drag) return;
    const width = rail.getBoundingClientRect().width;
    if (width) shift(drag.start, drag.end, ((event.clientX - drag.x) / width) * max);
  }
</script>

<div class="timeline">
  <div class="timeline-top">
    <strong>{t("clipVideo")}</strong>
    <button
      type="button"
      class="subtle small"
      onclick={() => {
        trim.start = 0;
        trim.end = max;
      }}
    >
      {t("entire")}
    </button>
  </div>
  <div class="rail" bind:this={rail}>
    <div class="rail-track"></div>
    <button
      type="button"
      class="range-window"
      aria-label={t("duration") + " " + time(trim.end - trim.start, true)}
      style:left={startPercent + "%"}
      style:width={Math.max(0.4, endPercent - startPercent) + "%"}
      onpointerdown={dragStart}
      onpointermove={dragMove}
      onpointerup={() => (drag = null)}
      onpointercancel={() => (drag = null)}
      onkeydown={(event) => {
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          shift(
            trim.start,
            trim.end,
            (event.key === "ArrowLeft" ? -1 : 1) * (event.shiftKey ? 1 : 0.1),
          );
        }
      }}
    ></button>
    <input
      type="range"
      aria-label={t("start")}
      min="0"
      {max}
      step="0.001"
      value={trim.start}
      oninput={(event) => slide("start", event)}
    />
    <input
      type="range"
      aria-label={t("end")}
      min="0"
      {max}
      step="0.001"
      value={trim.end}
      oninput={(event) => slide("end", event)}
    />
  </div>
  <div class="rail-ticks"><span>00:00</span><span>{time(max)}</span></div>
  <div class="field-grid three">
    <label>
      {t("start")}<input
        class="numeric"
        bind:value={startText}
        aria-invalid={parseTime(startText) === undefined}
        onfocus={() => (typing = "start")}
        oninput={(event) => useText("start", event.currentTarget.value)}
        onblur={() => (typing = null)}
      />
    </label>
    <label>
      {t("end")}<input
        class="numeric"
        bind:value={endText}
        aria-invalid={parseTime(endText) === undefined}
        onfocus={() => (typing = "end")}
        oninput={(event) => useText("end", event.currentTarget.value)}
        onblur={() => (typing = null)}
      />
    </label>
    <label>
      {t("duration")}<output class="input-like numeric">{time(trim.end - trim.start, true)}</output>
    </label>
  </div>
  {#if preview}
    <button class="subtle small" type="button" onclick={preview}>{t("previewFrame")}</button>
  {/if}
</div>

<style>
  .timeline {
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 13px 15px;
    margin: 14px 0;
    background: var(--surface-soft);
  }
  .timeline-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .timeline-top strong {
    font-size: 13px;
  }
  .rail {
    position: relative;
    height: 28px;
    margin: 3px 8px 0;
  }
  .rail-track {
    position: absolute;
    background: var(--line-strong);
    left: 0;
    right: 0;
    top: 12px;
    height: 4px;
    border-radius: 4px;
  }
  .range-window {
    position: absolute;
    background: var(--accent);
    top: 11px;
    height: 6px;
    border: 0;
    padding: 0;
    border-radius: 3px;
    cursor: grab;
    touch-action: none;
  }
  .range-window:active {
    cursor: grabbing;
  }
  input[type="range"] {
    appearance: none;
    position: absolute;
    left: -8px;
    width: calc(100% + 16px);
    top: 0;
    height: 28px;
    background: transparent;
    padding: 0;
    border: 0;
    margin: 0;
    pointer-events: none;
  }
  input[type="range"]::-webkit-slider-thumb {
    appearance: none;
    pointer-events: auto;
    cursor: ew-resize;
    height: 16px;
    width: 16px;
    border-radius: 50%;
    background: var(--accent);
    border: 2px solid var(--surface-soft);
  }
  input[type="range"]:focus-visible::-webkit-slider-thumb {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  .rail-ticks {
    display: flex;
    justify-content: space-between;
    color: var(--muted);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    margin: 0 4px 8px;
  }
  .timeline > .subtle {
    margin: 9px -3px -3px;
  }
</style>
