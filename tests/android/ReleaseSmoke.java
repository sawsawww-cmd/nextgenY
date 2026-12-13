package io.nextgeny.android;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.os.Bundle;

import java.net.URI;
import java.util.Locale;

public final class ReleaseSmoke extends Instrumentation {
    private String fixture;

    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        fixture = args.getString("source");
        start();
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        try {
            Context context = getTargetContext();
            MediaEngine engine = new MediaEngine(context);
            MediaEngine.Media media = engine.analyze(fixture, new ProcessRunner.Job());
            if (media.width != 320 || media.height != 180 || !media.audio || !media.video || media.duration < 2.9) {
                throw new AssertionError("Unexpected video fixture metadata");
            }
            exercise(context, engine, media, MediaEngine.Mode.VIDEO, "mp4");
            exercise(context, engine, media, MediaEngine.Mode.AUDIO, "mp3");
            exercise(context, engine, media, MediaEngine.Mode.CLIP_VIDEO, "mp4");
            exercise(context, engine, media, MediaEngine.Mode.FRAME, "jpg");
            verifyTrackDetails();
            String spotify = checkCatalog(engine, "https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl");
            String yandex = checkCatalog(engine, "https://music.yandex.ru/album/419460/track/71263");
            result.putString("stream", "PASS installed APK metadata, MP4, MP3, precise clip, JPEG, Android Downloads, music links"
                    + "\nSpotify: " + spotify + "\nYandex Music: " + yandex + "\n");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable error) {
            result.putString("stream", android.util.Log.getStackTraceString(error));
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    private static String checkCatalog(MediaEngine engine, String url) throws Exception {
        MediaEngine.Media result = engine.analyze(url, new ProcessRunner.Job());
        if (!url.equals(result.trackUrl) || result.video || result.audio || !result.formats.isEmpty()) {
            throw new AssertionError("Unexpected catalog track capabilities for " + url);
        }
        return result.title.isEmpty() ? "link available, track details unavailable" : result.title;
    }

    private static void verifyTrackDetails() throws MediaFailure {
        URI track = MusicTrack.canonical(URI.create("https://music.yandex.ru/iframe/#track/42/17"));
        if (!"https://music.yandex.ru/album/17/track/42".equals(track.toString())) {
            throw new AssertionError("The Yandex widget link did not resolve to its track page");
        }
        String page = """
                <html><head><title>Yandex Music</title></head><body>
                  <meta content='Demo &amp; Test' property='og:title'>
                  <meta property='og:description' content='Artist • Трек • 2026'>
                  <meta property='og:url' content='http://music.yandex.ru/track/42'>
                </body></html>
                """;
        MusicTrack.Details details = MusicTrack.yandexDetails(page, track);
        if (details == null || !"Demo & Test".equals(details.title()) || !"Artist".equals(details.artist())
                || MusicTrack.yandexDetails("<html><title>Yandex Music</title></html>", track) != null
                || MusicTrack.yandexDetails(page.replace("/track/42", "/track/43"), track) != null) {
            throw new AssertionError("Unexpected Yandex Music HTML metadata");
        }
        URI spotify = MusicTrack.canonical(
                URI.create("https://open.spotify.com/intl-en/track/11dFghVXANMlKmJXsNCbNl?si=test"));
        URI shortLink = MusicTrack.spotifyEmbedTrack(
                "<iframe src='https://open.spotify.com/embed/track/11dFghVXANMlKmJXsNCbNl?utm_source=oembed'></iframe>");
        if (!"https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl".equals(spotify.toString())
                || !spotify.equals(shortLink)
                || MusicTrack.spotifyEmbedTrack(
                        "<iframe src='https://open.spotify.com/embed/album/11dFghVXANMlKmJXsNCbNl'></iframe>") != null) {
            throw new AssertionError("Unexpected Spotify link");
        }
    }

    private static void exercise(Context context, MediaEngine engine, MediaEngine.Media media,
            MediaEngine.Mode mode, String container) throws Exception {
        MediaEngine.Options options = new MediaEngine.Options();
        options.mode = mode;
        options.container = container;
        options.name = "ngy-release-check-" + mode.name().toLowerCase(Locale.ROOT) + "-" + System.nanoTime();
        options.start = 0.25;
        options.end = 1.25;
        MediaEngine.Saved file = engine.save(media, options, null, new ProcessRunner.Job(),
                (stage, completion) -> {});
        try (var bytes = context.getContentResolver().openInputStream(file.uri)) {
            if (bytes == null || bytes.read() < 0 || file.bytes < 100 || !file.name.endsWith("." + container)) {
                throw new AssertionError("Published test file validation failed for " + mode);
            }
        } finally {
            context.getContentResolver().delete(file.uri, null, null);
        }
    }
}
