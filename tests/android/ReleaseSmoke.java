package io.nextgeny.android;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.os.Bundle;

import org.json.JSONObject;

import java.net.URI;
import java.util.HashSet;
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
            // Verify the saved input is the match, using the generated MP4 as its network source.
            media.trackUrl = "https://open.spotify.com/track/1VsTvfmPwrJxIP5idldxX7";
            media.trackProvider = MusicTrack.Provider.SPOTIFY;
            media.trackAudio = new MusicTrack.Audio(URI.create(fixture), MusicTrack.AudioProvider.SOUNDCLOUD,
                    "Generated recording");
            media.url = media.trackUrl;
            media.video = false;
            exercise(context, engine, media, MediaEngine.Mode.AUDIO, "mp3");
            exercise(context, engine, media, MediaEngine.Mode.CLIP_AUDIO, "mp3");

            String spotify = checkSpotify(context, engine, "https://open.spotify.com/track/1VsTvfmPwrJxIP5idldxX7");
            String yandex = checkPreview(engine, "https://music.yandex.ru/album/419460/track/71263",
                    MusicTrack.Provider.YANDEX);
            String lane = checkPreview(engine, "https://share.sk-lane.com/share/InvalidReleaseLinkExample",
                    MusicTrack.Provider.LANE);
            result.putString("stream", "PASS installed APK metadata, MP4, MP3, precise clip, JPEG, Android Downloads, catalog audio"
                    + "\nSpotify: " + spotify + "\nYandex Music: " + yandex + "\nLane: " + lane + "\n");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable error) {
            result.putString("stream", android.util.Log.getStackTraceString(error));
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    private static String checkSpotify(Context context, MediaEngine engine, String url) throws Exception {
        MediaEngine.Media result = engine.analyze(url, new ProcessRunner.Job());
        if (!url.equals(result.trackUrl) || result.video || result.audio != (result.trackAudio != null)
                || result.audio == result.formats.isEmpty()) {
            throw new AssertionError("Unexpected catalog track capabilities for " + url);
        }
        if (!result.audio) return result.title.isEmpty() ? "track details unavailable" : result.title + " (no match)";
        // Monkeys Spinning Monkeys by Kevin MacLeod is licensed under CC BY 4.0.
        if (result.duration <= 120 || result.duration >= 132) throw new AssertionError("Unexpected match duration");
        exercise(context, engine, result, MediaEngine.Mode.AUDIO, "mp3");
        var versions = engine.trackVersions(result, new ProcessRunner.Job());
        if (versions.size() > 3) throw new AssertionError("Too many alternative recordings");
        var sources = new HashSet<URI>();
        sources.add(result.trackAudio.url());
        for (var version : versions) {
            if (!url.equals(version.trackUrl) || !version.audio || version.formats.isEmpty()
                    || version.duration <= 0 || version.trackAudio.title().isBlank()
                    || !sources.add(version.trackAudio.url())) {
                throw new AssertionError("Unexpected alternative recording");
            }
        }
        if (!versions.isEmpty()) {
            exercise(context, engine, versions.get(0), MediaEngine.Mode.CLIP_AUDIO, "mp3");
        }
        return result.title + " via " + result.trackAudio.provider().label + " (" + versions.size() + " alternatives)";
    }

    private static String checkPreview(MediaEngine engine, String url, MusicTrack.Provider provider) throws Exception {
        MediaEngine.Media result = engine.analyze(url, new ProcessRunner.Job());
        if (!url.equals(result.trackUrl) || result.trackProvider != provider || result.video || result.audio
                || result.trackAudio != null || !result.formats.isEmpty() || result.duration != 0) {
            throw new AssertionError("Unexpected preview capabilities for " + url);
        }
        // A catalog page can be unavailable on the runner. Exercise the policy with valid metadata too.
        String title = result.title;
        result.trackDetails = new MusicTrack.Details("Generated preview", "Artist", 0);
        if (!engine.trackVersions(result, new ProcessRunner.Job()).isEmpty()) {
            throw new AssertionError("Preview offered alternate recordings");
        }
        var options = new MediaEngine.Options();
        options.container = "mp3";
        for (var mode : new MediaEngine.Mode[]{MediaEngine.Mode.AUDIO, MediaEngine.Mode.CLIP_AUDIO}) {
            options.mode = mode;
            try {
                engine.save(result, options, null, new ProcessRunner.Job(), (stage, ratio) -> {});
                throw new AssertionError("Preview was accepted for " + mode);
            } catch (MediaFailure failure) {
                if (!"trackAudioUnavailable".equals(failure.code)) throw failure;
            }
        }
        return title.isEmpty() ? "preview-only, track details unavailable" : title + " (preview-only)";
    }

    private static void verifyTrackDetails() throws Exception {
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
        URI lane = MusicTrack.canonical(URI.create("https://share.sk-lane.com/share/example?region=ru"));
        var laneDetails = MusicTrack.laneDetails("""
                <meta property='og:url' content='https://share.sk-lane.com/share/example'>
                <meta property='og:title' content='Demo &amp; Song'>
                <meta property='og:description' content='Artist'>
                """, lane);
        if (laneDetails == null || !"Demo & Song".equals(laneDetails.title())
                || !"Artist".equals(laneDetails.artist())) {
            throw new AssertionError("Unexpected Lane share metadata");
        }
        JSONObject matches = new JSONObject("""
                {"entries":[
                  {"title":"Artist - Demo & Song (Live)","duration":111,"id":"11111111111"},
                  {"title":"Demo & Song (Official Audio)","channel":"Artist - Topic","duration":110,"id":"22222222222"},
                  {"title":"Demo & Song","channel":"Another Artist","duration":109,"id":"33333333333"}
                ]}
                """);
        var candidates = MusicTrack.candidates(MusicTrack.AudioProvider.YOUTUBE, laneDetails, matches);
        if (candidates.size() != 1 || !"https://www.youtube.com/watch?v=22222222222".equals(candidates.get(0).url().toString())
                || MusicTrack.closeDuration(110, 30)) {
            throw new AssertionError("Unexpected Lane metadata or track matching");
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
