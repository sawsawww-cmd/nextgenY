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
            media.trackUrl = "https://share.sk-lane.com/share/example";
            media.trackProvider = MusicTrack.Provider.LANE;
            media.trackAudio = new MusicTrack.Audio(URI.create(fixture), MusicTrack.AudioProvider.SOUNDCLOUD,
                    "Generated recording");
            media.url = media.trackUrl;
            media.video = false;
            exercise(context, engine, media, MediaEngine.Mode.AUDIO, "mp3");
            exercise(context, engine, media, MediaEngine.Mode.CLIP_AUDIO, "mp3");

            String spotify = checkCatalog(context, engine, "https://open.spotify.com/track/1VsTvfmPwrJxIP5idldxX7", true);
            String yandex = checkCatalog(context, engine, "https://music.yandex.ru/album/419460/track/71263", false);
            result.putString("stream", "PASS installed APK metadata, MP4, MP3, precise clip, JPEG, Android Downloads, catalog audio"
                    + "\nSpotify: " + spotify + "\nYandex Music: " + yandex + "\n");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable error) {
            result.putString("stream", android.util.Log.getStackTraceString(error));
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    private static String checkCatalog(Context context, MediaEngine engine, String url, boolean licensed) throws Exception {
        MediaEngine.Media result = engine.analyze(url, new ProcessRunner.Job());
        if (!url.equals(result.trackUrl) || result.video || result.audio != (result.trackAudio != null)
                || result.audio == result.formats.isEmpty()) {
            throw new AssertionError("Unexpected catalog track capabilities for " + url);
        }
        if (!result.audio) return result.title.isEmpty() ? "track details unavailable" : result.title + " (no match)";
        if (licensed) {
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
            return result.title + " via " + result.trackAudio.provider().label + " (" + versions.size()
                    + " alternatives)";
        }
        return result.title + " via " + result.trackAudio.provider().label;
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
        var laneTrack = MusicTrack.laneDetails("""
                <meta property='og:url' content='https://share.sk-lane.com/share/example'>
                <meta property='og:title' content='Демо'>
                <meta property='og:description' content='Misha Belyh'>
                <article data-track-id='abcdefghijklmnopqrstuv'></article>
                """, lane);
        if (laneTrack == null || !"abcdefghijklmnopqrstuv".equals(laneTrack.spotifyId())
                || !"Демо".equals(laneTrack.details().title()) || !"Misha Belyh".equals(laneTrack.details().artist())
                || MusicTrack.searches(laneTrack.details()).stream().noneMatch(search -> search.query().equals("scsearch8:Демо"))) {
            throw new AssertionError("Unexpected Lane share metadata or search");
        }
        JSONObject matches = new JSONObject("""
                {"entries":[
                  {"title":"Миша Белых - Демо (Live)","duration":111,"id":"11111111111"},
                  {"title":"Демо (Official Lyric Video)","channel":"Миша Белых - Topic","duration":110,"id":"22222222222"},
                  {"title":"Демо","channel":"Another Artist","duration":109,"id":"33333333333"}
                ]}
                """);
        var candidates = MusicTrack.candidates(MusicTrack.AudioProvider.YOUTUBE, laneTrack.details(), matches);
        var romanized = new MusicTrack.Details("отрезай", "Demo Artist", 110);
        if (!MusicTrack.matches(romanized, new JSONObject().put("title", "otrezaj").put("artist", "Demo Artist"))
                || !MusicTrack.matches(romanized, new JSONObject().put("title", "отрезаи\u0306").put("artist", "Demo Artist"))) {
            throw new AssertionError("Unexpected transliterated or decomposed title matching");
        }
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
