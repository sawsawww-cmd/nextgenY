<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { Language, MediaInfo } from "../types";
  import { bytes, shortCodec, time } from "../lib/format";
  import type { Translate } from "../lib/i18n";

  let {
    media,
    image,
    t,
    language,
  }: { media: MediaInfo; image?: string; t: Translate; language: Language } = $props();
  const video = $derived(media.formats.find((item) => !!item.videoCodec));
  const audio = $derived(media.formats.find((item) => !!item.audioCodec));
  const size = $derived(media.formats.length === 1 ? media.formats[0].bytes : undefined);
  const hints = $derived(
    [
      video?.width && video.height ? video.width + " × " + video.height : null,
      video?.fps ? Number(video.fps.toFixed(3)) + " fps" : null,
      shortCodec(video?.videoCodec ?? audio?.audioCodec),
      video?.dynamicRange && video.dynamicRange !== "SDR" ? video.dynamicRange : null,
      !video && audio?.sampleRate ? audio.sampleRate + " Hz" : null,
      size ? bytes(size, language) : null,
    ].filter(Boolean),
  );
</script>

<section class="media-summary" aria-label={t("available")}>
  <div class="media-poster" class:has-image={!!image}>
    {#if image}
      <img src={image} alt={t("thumbnail")} />
    {:else}
      <Icon name={video ? "video" : "audio"} size={38} stroke={1.3} />
    {/if}
    {#if media.duration}
      <span class="duration-flag">{time(media.duration)}</span>
    {/if}
  </div>
  <div class="media-info">
    <div class="source-name">
      <span></span>{media.platform === "Local" ? t("localName") : media.platform}{media.live
        ? " · " + t("live")
        : ""}
    </div>
    <h2 title={media.title}>{media.title}</h2>
    {#if media.author || media.date}
      <p>
        {[
          media.author,
          media.date
            ? [media.date.slice(0, 4), media.date.slice(4, 6), media.date.slice(6, 8)].join("-")
            : null,
        ]
          .filter(Boolean)
          .join(" · ")}
      </p>
    {/if}
    {#if hints.length}<div class="source-meta">{hints.join("  ·  ")}</div>{/if}
  </div>
</section>
