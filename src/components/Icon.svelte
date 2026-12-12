<script lang="ts">
  let {
    name,
    size = 20,
    stroke = 1.65,
  }: { name: string; size?: number; stroke?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === "download"}
    <path
      d="M12 3.75v11m-4-4 4 4 4-4M4.5 15v3.75A1.25 1.25 0 0 0 5.75 20h12.5a1.25 1.25 0 0 0 1.25-1.25V15"
    />
  {:else if name === "history"}
    <path d="M3 11a9 9 0 1 1 2.2 6.6M3 5.5V11h5.5M12 7.75v4.5l2.75 1.5" />
  {:else if name === "convert"}
    <path d="M4 7.5h15.5m-4-4 4 4-4 4M20 16.5H4.5m4-4-4 4 4 4" />
  {:else if name === "settings"}
    <path
      d="M9.6 4h4.8l.6 2.1 1.5.9 2.1-.6 2.4 4.2-1.5 1.5v1.8l1.5 1.5-2.4 4.2-2.1-.6-1.5.9-.6 2.1H9.6L9 20l-1.5-.9-2.1.6L3 15.5 4.5 14v-1.8L3 10.7l2.4-4.2 2.1.6L9 6.2Z"
      transform="translate(0 -1)"
    />
    <circle cx="12" cy="12" r="3" />
  {:else if name === "video"}
    <rect x="3.5" y="5.5" width="17" height="13" rx="2" />
    <path d="M10 9v6l5-3-5-3Z" />
  {:else if name === "audio"}
    <path d="M9 18V6.75l10-2.25v11.25M9 9.5l10-2.25" /><ellipse
      cx="6.25"
      cy="18"
      rx="2.75"
      ry="2"
    /><ellipse cx="16.25" cy="15.75" rx="2.75" ry="2" />
  {:else if name === "image"}
    <rect x="3.5" y="4.5" width="17" height="15" rx="2" /><circle cx="9" cy="9.25" r="1.4" />
    <path d="m4 16 4.6-3.6 3.1 2.6 3.4-4 5 5" />
  {:else if name === "clip"}
    <circle cx="6" cy="7" r="2.5" /><circle cx="6" cy="17" r="2.5" /><path
      d="m8 8.5 12 10m-12-3 3.5-3m3-2.5 5.5-4.5"
    />
  {:else if name === "subtitles"}
    <rect x="3.5" y="5" width="17" height="14" rx="2" /><path d="M7 12h4m3 0h3m-10 3h2m3 0h5" />
  {:else if name === "link"}
    <path
      d="m10 13.85 4-3.7m-5.4 6.8-1.1 1.02a3.5 3.5 0 1 1-4.75-5.14l4-3.7a3.5 3.5 0 0 1 4.25-.37m4.4-1.72 1.1-1.02a3.5 3.5 0 1 1 4.75 5.14l-4 3.7a3.5 3.5 0 0 1-4.25.37"
      transform="translate(.1 0)"
    />
  {:else if name === "clipboard"}
    <path
      d="M8 6H6.25A1.25 1.25 0 0 0 5 7.25v12A1.25 1.25 0 0 0 6.25 20h11.5A1.25 1.25 0 0 0 19 18.75V7.25A1.25 1.25 0 0 0 17.75 6H16"
    />
    <rect x="8" y="4" width="8" height="4" rx="1" /><path d="M9 12h6m-6 3.5h4" />
  {:else if name === "arrow-right"}
    <path d="M4.75 12h14.5m-5.5-5.5 5.5 5.5-5.5 5.5" />
  {:else if name === "chevron"}
    <path d="m9.5 5.5 6 6.5-6 6.5" />
  {:else if name === "down"}
    <path d="m6.5 9.5 5.5 5.5 5.5-5.5" />
  {:else if name === "up"}
    <path d="m6.5 14.5 5.5-5.5 5.5 5.5" />
  {:else if name === "close"}
    <path d="m6 6 12 12M18 6 6 18" />
  {:else if name === "folder"}
    <path
      d="M4 6.5h5l2 2h7.75A1.25 1.25 0 0 1 20 9.75v7.5a1.25 1.25 0 0 1-1.25 1.25H5.25A1.25 1.25 0 0 1 4 17.25Z"
    />
  {:else if name === "file"}
    <path
      d="M6 4.5h7l4.5 4.5v9.75a1.25 1.25 0 0 1-1.25 1.25h-9A1.25 1.25 0 0 1 6 18.75ZM13 4.5v5h4.5M9 13h5m-5 3h5"
    />
  {:else if name === "layers"}
    <path d="m12 4 8 4.5-8 4.5-8-4.5L12 4ZM4 12l8 4.5 8-4.5M4 15.5l8 4.5 8-4.5" />
  {:else if name === "sun"}
    <circle cx="12" cy="12" r="4" /><path
      d="M12 2.75v2m0 14.5v2M2.75 12h2m14.5 0h2M5.5 5.5 7 7m10 10 1.5 1.5m0-13L17 7M7 17l-1.5 1.5"
    />
  {:else if name === "moon"}
    <path d="M19.75 14.2A8 8 0 0 1 9.8 4.25 8.25 8.25 0 1 0 19.75 14.2Z" />
  {:else if name === "monitor"}
    <rect x="3.5" y="5" width="17" height="12" rx="1.5" /><path d="M12 17v3m-3.5 0h7" />
  {:else if name === "check"}
    <path d="m5 12 4.5 4.5L19 7" />
  {:else if name === "search"}
    <circle cx="10.5" cy="10.5" r="5.75" /><path d="m15 15 4.5 4.5" />
  {:else if name === "pause"}
    <path d="M9 5.5v13m6-13v13" />
  {:else if name === "play"}
    <path d="M8 5.5 18 12 8 18.5Z" />
  {:else if name === "retry"}
    <path d="M19.5 11a7.5 7.5 0 1 0-2.4 6.5m2.4-12v5.5H14" />
  {:else if name === "trash"}
    <path d="M4.5 7.5h15M9 7.5V5h6v2.5m-8.5 0 .8 12h9.4l.8-12M10 11v5m4-5v5" />
  {:else if name === "alert"}
    <path d="m12 4.25 8.2 14.25a.75.75 0 0 1-.65 1.12H4.45a.75.75 0 0 1-.65-1.12L12 4.25Z" />
    <path d="M12 9.5v4m0 3h.01" />
  {:else if name === "more"}
    <circle cx="5" cy="12" r="1" /><circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" />
  {:else if name === "edit"}
    <path d="m5 16.5-.5 3 3-.5 12-12-2.5-2.5L5 16.5Zm10-10 2.5 2.5" />
  {:else if name === "chip"}
    <rect x="6" y="6" width="12" height="12" rx="2" /><rect
      x="9.5"
      y="9.5"
      width="5"
      height="5"
      rx="1"
    />
    <path d="M9 3v3m6-3v3M9 18v3m6-3v3M3 9h3m-3 6h3m12-6h3m-3 6h3" />
  {:else if name === "plus"}
    <path d="M12 5v14m-7-7h14" />
  {:else if name === "external"}
    <path
      d="M13.5 4.5h6v6m0-6-8 8m6.5 1v4.25A1.25 1.25 0 0 1 16.75 19h-10.5A1.25 1.25 0 0 1 5 17.75V7.25A1.25 1.25 0 0 1 6.25 6h4.25"
    />
  {:else}
    <circle cx="12" cy="12" r="8" /><path d="M12 12v4m0-7h.01" />
  {/if}
</svg>
