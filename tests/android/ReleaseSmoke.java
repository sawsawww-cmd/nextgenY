package io.nextgeny.android;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.os.Bundle;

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
            result.putString("stream", "PASS installed APK metadata, MP4, MP3, precise clip, JPEG, Android Downloads");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable error) {
            result.putString("stream", android.util.Log.getStackTraceString(error));
            finish(Activity.RESULT_CANCELED, result);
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
