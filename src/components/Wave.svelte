<script lang="ts">
  import Icon from "./Icon.svelte";
  let {
    ratio = null,
    state = "idle",
    animate = true,
    label = "",
  }: {
    ratio?: number | null;
    state?: "active" | "idle" | "completed" | "failed";
    animate?: boolean;
    label?: string;
  } = $props();
  const id = $props.id();
  const filled = $derived(ratio == null ? null : Math.max(0, Math.min(1, ratio)));
  const level = $derived(filled == null ? 34 : 38 - 36 * filled);
</script>

<div
  class:animate
  class="orb {state}"
  class:indeterminate={state === "active" && filled == null}
  role="img"
  aria-label={label}
>
  {#if state === "active" && filled != null}
    <svg viewBox="0 0 40 40" aria-hidden="true" class="water">
      <defs><clipPath {id}><circle cx="20" cy="20" r="18" /></clipPath></defs>
      <g clip-path={"url(#" + id + ")"}>
        <g class="level" style:transform={"translateY(" + level + "px)"}>
          <path
            class="wave behind"
            d="M-24 2Q-18 -1-12 2T0 2 12 2 24 2 36 2 48 2 60 2 72 2V43H-24Z"
          />
          <path
            class="wave front"
            d="M-24 1Q-18 5-12 1T0 1 12 1 24 1 36 1 48 1 60 1 72 1V43H-24Z"
          />
        </g>
      </g>
    </svg>
    <span>{Math.min(100, Math.floor(filled * 100))}<small>%</small></span>
  {:else if state === "completed"}
    <Icon name="check" size={18} stroke={2.2} />
  {:else if state === "failed"}
    <Icon name="alert" size={18} />
  {:else}
    <Icon name="download" size={19} />
  {/if}
</div>

<style>
  .orb {
    width: 38px;
    height: 38px;
    position: relative;
    display: grid;
    place-items: center;
    color: var(--muted-strong);
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    flex: none;
    isolation: isolate;
    overflow: hidden;
  }
  .orb.active {
    color: var(--wave-ink);
    background: var(--wave-bg);
    border-color: var(--wave-line);
  }
  .orb.indeterminate {
    color: var(--accent);
    border-color: var(--line-strong);
  }
  .orb.indeterminate::before {
    content: "";
    inset: 1px;
    position: absolute;
    border: 1px solid transparent;
    border-top-color: var(--accent);
    border-radius: 50%;
  }
  .animate.indeterminate::before {
    animation: spin 1.65s linear infinite;
  }
  .orb.completed {
    color: var(--accent-ink);
    background: var(--accent);
    border-color: var(--accent);
  }
  .orb.failed {
    color: var(--danger);
    border-color: var(--danger-line);
  }
  .water {
    position: absolute;
    width: 100%;
    height: 100%;
    inset: 0;
    pointer-events: none;
  }
  .level {
    transition: transform 220ms ease-out;
  }
  .wave {
    fill: var(--wave-fill);
  }
  .behind {
    opacity: 0.38;
  }
  .front {
    opacity: 0.82;
  }
  .animate .front {
    animation: slosh 2s linear infinite;
  }
  .animate .behind {
    animation: slosh 2.75s linear infinite reverse;
  }
  .orb span {
    position: relative;
    z-index: 1;
    font-size: 11px;
    font-weight: 750;
    font-variant-numeric: tabular-nums;
  }
  .orb small {
    font-size: 8px;
  }
  @keyframes slosh {
    to {
      transform: translateX(24px);
    }
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .orb *,
    .orb::before {
      animation: none !important;
      transition: none !important;
    }
  }
</style>
