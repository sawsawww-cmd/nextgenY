package io.nextgeny.android;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaMetadataRetriever;
import android.net.Uri;
import android.provider.OpenableColumns;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;

final class MediaEngine {
    enum Mode { VIDEO, AUDIO, COVER, FRAME, CLIP_VIDEO, CLIP_AUDIO }
    enum Stage { ANALYZING, DOWNLOAD, DOWNLOAD_AUDIO, CONVERTING, TRIMMING, SAVING }
    interface Progress {
        void update(Stage stage, double ratio);
    }

    static final class Format {
        final String id;
        final int width;
        final int height;
        final double fps;
        final boolean video;
        final boolean audio;
        final double audioRate;

        Format(String id, int width, int height, double fps, boolean video, boolean audio, double audioRate) {
            this.id = id;
            this.width = width;
            this.height = height;
            this.fps = fps;
            this.video = video;
            this.audio = audio;
            this.audioRate = audioRate;
        }
    }

    static final class Media {
        String url;
        String trackUrl;
        MusicTrack.Provider trackProvider;
        MusicTrack.Details trackDetails;
        MusicTrack.Audio trackAudio;
        Uri local;
        String title = "media";
        String author;
        String thumbnail;
        Bitmap image;
        double duration;
        int width;
        int height;
        boolean video;
        boolean audio;
        final List<Format> formats = new ArrayList<>();
    }

    static final class Options {
        Mode mode = Mode.VIDEO;
        String name;
        String container = "mp4";
        String quality;
        int fps;
        int bitrate;
        double start;
        double end;
    }

    static final class Saved {
        final Uri uri;
        final String name;
        final String mime;
        final long bytes;

        Saved(Uri uri, String name, String mime, long bytes) {
            this.uri = uri;
            this.name = name;
            this.mime = mime;
            this.bytes = bytes;
        }
    }

    private static final int TIMEOUT = 70;
    private static final int TRANSFER_TIMEOUT = 8 * 3600;
    private static final int MAX_IMAGE = 12 * 1024 * 1024;
    private static final String DEMUXERS =
            "mov,matroska,webm,avi,mpegts,mpeg,flv,asf,mp3,flac,wav,aac,ogg,aiff,ac3,eac3,ape,mpjpeg,jpeg_pipe,png_pipe,webp_pipe,gif,image2";
    private final Context app;
    private final EngineRuntime runtime;

    MediaEngine(Context context) {
        app = context.getApplicationContext();
        runtime = new EngineRuntime(app);
    }

    Media analyze(String raw, ProcessRunner.Job job) throws Exception {
        URI url;
        try {
            url = MediaRules.httpUri(raw);
        } catch (IllegalArgumentException error) {
            throw new MediaFailure("invalidUrl");
        }
        URI track = MusicTrack.canonical(url);
        if (track != null) {
            return analyzeTrack(url, MusicTrack.lookup(track, job), job);
        }
        runtime.initialize();
        Path work = work();
        try {
            List<String> args = new ArrayList<>(Arrays.asList("--dump-single-json", "--skip-download",
                    "--no-warnings", "--playlist-end", "1"));
            String output = extractor(url.toString(), args, work, job, TIMEOUT, null);
            JSONObject json = new JSONObject(output.trim());
            Media media = remoteDetails(url, json);
            if (media.duration <= 0 && "Generic".equalsIgnoreCase(json.optString("extractor_key"))
                    && (media.video || media.audio) && url.getPath() != null
                    && url.getPath().matches("(?i).*\\.(mp4|mkv|mov|webm|m4a|mp3|wav|flac|ogg)$")) {
                try {
                    applyStreams(media, inspect(url.toString(), true, work, job));
                } catch (Exception ignored) {
                    job.check();
                }
            }
            if (media.thumbnail != null) {
                try {
                    media.image = decodeSmall(image(media.thumbnail, job));
                } catch (IOException | IllegalArgumentException ignored) {
                    job.check();
                }
            }
            if (!media.video && !media.audio && media.thumbnail == null) throw new MediaFailure("format");
            return media;
        } finally {
            EngineRuntime.deleteTree(work);
        }
    }

    private static Media remoteDetails(URI url, JSONObject json) throws MediaFailure {
        if (json.has("entries")) throw new MediaFailure("playlist");
        if (json.optBoolean("has_drm")) throw new MediaFailure("access");
        Media media = new Media();
        media.url = url.toString();
        media.title = json.optString("title", "media");
        media.author = text(json, "uploader");
        if (media.author == null) media.author = text(json, "channel");
        media.duration = positive(json.optDouble("duration", 0));
        media.thumbnail = text(json, "thumbnail");
        JSONArray rows = json.optJSONArray("formats");
        if (rows != null) {
            for (int i = 0; i < rows.length() && i < 240; i++) {
                JSONObject row = rows.optJSONObject(i);
                if (row != null) addFormat(media, row);
            }
        }
        if (media.formats.isEmpty()) addFormat(media, json);
        media.formats.sort(Comparator.comparingInt((Format item) -> item.height)
                .thenComparingDouble(item -> item.fps).reversed());
        for (Format item : media.formats) {
            if (item.video && item.width > 0 && item.height > 0) {
                media.width = item.width;
                media.height = item.height;
                break;
            }
        }
        return media;
    }

    private Media analyzeTrack(URI original, MusicTrack.Result track, ProcessRunner.Job job) throws Exception {
        job.check();
        MusicTrack.Details details = track.details();
        Media media = new Media();
        media.url = original.toString();
        media.trackUrl = track.url().toString();
        media.trackProvider = track.provider();
        media.trackDetails = details;
        media.title = details == null ? "" : details.title();
        media.author = details == null ? null : details.artist();
        media.duration = details == null ? 0 : details.duration();
        List<Media> matches = findTrackAudio(media, null, 1, job);
        return matches.isEmpty() ? media : matches.get(0);
    }

    List<Media> trackVersions(Media original, ProcessRunner.Job job) throws Exception {
        URI excluded = original.trackAudio == null ? null : original.trackAudio.url();
        return findTrackAudio(original, excluded, 3, job);
    }

    private List<Media> findTrackAudio(Media track, URI excluded, int limit, ProcessRunner.Job job)
            throws Exception {
        MusicTrack.Details details = track.trackDetails;
        if (!MusicTrack.searchable(track.trackProvider, details)) return List.of();
        runtime.initialize();
        Path work = work();
        try {
            long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(55);
            List<Media> matches = new ArrayList<>();
            HashSet<URI> seen = new HashSet<>();
            int probes = limit == 1 ? 2 : 4;
            for (MusicTrack.AudioProvider provider : MusicTrack.AudioProvider.values()) {
                String query = provider.searchPrefix + MusicTrack.primaryArtist(details) + " " + details.title();
                JSONObject search = musicJson(query, true, work, job, deadline);
                if (search == null) continue;
                List<MusicTrack.Candidate> candidates = MusicTrack.candidates(provider, details, search);
                int attempted = 0;
                for (MusicTrack.Candidate candidate : candidates) {
                    if (attempted == probes) break;
                    if (candidate.url().equals(excluded) || !seen.add(candidate.url())) continue;
                    attempted++;
                    JSONObject json = musicJson(candidate.url().toString(), false, work, job, deadline);
                    if (json == null || !provider.label.equalsIgnoreCase(json.optString("extractor_key"))
                            || json.has("entries") || json.optBoolean("has_drm") || json.optBoolean("is_live")
                            || "is_live".equals(json.optString("live_status")) || !MusicTrack.matches(details, json)) continue;
                    Media source = remoteDetails(candidate.url(), json);
                    if (!MusicTrack.closeDuration(candidate.duration(), source.duration)
                            || !MusicTrack.closeDuration(details.duration(), source.duration)) continue;
                    source.formats.removeIf(format -> !format.audio || format.id.endsWith("_preview"));
                    if (source.formats.isEmpty()) continue;
                    Media version = new Media();
                    version.url = track.url;
                    version.trackUrl = track.trackUrl;
                    version.trackProvider = track.trackProvider;
                    version.trackDetails = details;
                    version.title = track.title;
                    version.author = track.author;
                    version.trackAudio = new MusicTrack.Audio(candidate.url(), provider, source.title);
                    version.duration = source.duration;
                    version.formats.addAll(source.formats);
                    version.audio = true;
                    matches.add(version);
                    if (matches.size() == limit) {
                        job.check();
                        return matches;
                    }
                }
            }
            job.check();
            return matches;
        } finally {
            EngineRuntime.deleteTree(work);
        }
    }

    private JSONObject musicJson(String input, boolean search, Path work, ProcessRunner.Job job, long deadline)
            throws MediaFailure {
        job.check();
        long remaining = deadline - System.nanoTime();
        if (remaining <= 0) return null;
        int timeout = (int) Math.min(16, TimeUnit.NANOSECONDS.toSeconds(remaining) + 1);
        List<String> args = new ArrayList<>(List.of("--dump-single-json", "--skip-download", "--no-warnings",
                "--socket-timeout", "9", "--retries", "0", "--extractor-retries", "0"));
        if (search) args.add("--flat-playlist");
        try {
            return new JSONObject(extractor(input, args, work, job, timeout, null).trim());
        } catch (Exception error) {
            job.check();
            return null;
        }
    }

    Media analyzeLocal(Uri uri, ProcessRunner.Job job) throws Exception {
        if (!"content".equals(uri.getScheme())) throw new MediaFailure("media");
        job.check();
        Media media = new Media();
        media.local = uri;
        media.title = displayName(uri);
        try (MediaMetadataRetriever metadata = new MediaMetadataRetriever()) {
            metadata.setDataSource(app, uri);
            media.duration = parse(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)) / 1000;
            media.width = (int) parse(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH));
            media.height = (int) parse(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT));
            media.video = "yes".equals(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO))
                    || media.width > 0;
            media.audio = "yes".equals(metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO));
            media.author = metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST);
            if (media.video) {
                int width = media.width > 0 ? media.width : 720;
                int height = media.height > 0 ? media.height : 405;
                double scale = Math.min(1, 720.0 / Math.max(width, height));
                media.image = metadata.getScaledFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC,
                        Math.max(1, (int) (width * scale)), Math.max(1, (int) (height * scale)));
            }
        } catch (RuntimeException ignored) {
            // Some providers only support the extractor API.
        }
        if (!media.audio && !media.video) {
            MediaExtractor extractor = new MediaExtractor();
            try {
                extractor.setDataSource(app, uri, null);
                for (int i = 0; i < extractor.getTrackCount(); i++) {
                    MediaFormat track = extractor.getTrackFormat(i);
                    String mime = track.getString(MediaFormat.KEY_MIME);
                    media.video |= mime != null && mime.startsWith("video/");
                    media.audio |= mime != null && mime.startsWith("audio/");
                    if (track.containsKey(MediaFormat.KEY_DURATION)) {
                        media.duration = Math.max(media.duration, track.getLong(MediaFormat.KEY_DURATION) / 1_000_000.0);
                    }
                }
            } catch (Exception error) {
                throw new MediaFailure("media");
            } finally {
                extractor.release();
            }
        }
        job.check();
        if (!media.audio && !media.video) throw new MediaFailure("media");
        return media;
    }

    Saved save(Media media, Options options, Uri folder, ProcessRunner.Job job, Progress progress)
            throws Exception {
        runtime.initialize();
        validate(media, options);
        Path work = work();
        try {
            Path output;
            String extension = options.container;
            if (options.mode == Mode.COVER) {
                progress.update(Stage.DOWNLOAD, -1);
                byte[] bytes = image(media.thumbnail, job);
                String original = imageExtension(bytes);
                if ("source".equals(extension) || extension.equals(original)) {
                    extension = original;
                    output = work.resolve("result." + extension);
                    Files.write(output, bytes);
                } else {
                    Path input = work.resolve("cover." + original);
                    Files.write(input, bytes);
                    output = work.resolve("result." + extension);
                    progress.update(Stage.CONVERTING, -1);
                    ffmpeg(Arrays.asList("-i", input.toString(), "-frames:v", "1", "-update", "1",
                            "-c:v", "mjpeg", "-q:v", "3", output.toString()), work, job, null);
                }
                if (!hasTrack(inspect(output.toString(), false, work, job), "video")) {
                    throw new MediaFailure("image");
                }
            } else {
                Path video;
                Path extraAudio = null;
                boolean audioOutput = options.mode == Mode.AUDIO || options.mode == Mode.CLIP_AUDIO;
                if (media.local != null) {
                    progress.update(Stage.SAVING, -1);
                    video = work.resolve("source.media");
                    try (InputStream input = app.getContentResolver().openInputStream(media.local);
                            OutputStream result = Files.newOutputStream(video)) {
                        if (input == null) throw new MediaFailure("media");
                        copy(input, result, job);
                    }
                } else {
                    Format stream = audioOutput ? bestAudio(media.formats) : selectedVideo(media, options.quality);
                    String selector = stream != null ? stream.id
                            : audioOutput ? "bestaudio/best" : "best";
                    String source = media.trackAudio == null ? media.url : media.trackAudio.url().toString();
                    video = download(source, selector, "source", work, job, progress, Stage.DOWNLOAD);
                    if (!audioOutput && options.mode != Mode.FRAME && stream != null && !stream.audio) {
                        Format chosen = bestAudio(media.formats);
                        if (chosen != null && !chosen.video) {
                            extraAudio = download(media.url, chosen.id, "audio", work, job, progress, Stage.DOWNLOAD_AUDIO);
                        }
                    }
                }
                JSONObject original = inspect(video.toString(), false, work, job);
                output = work.resolve("result." + extension);
                transcode(video, extraAudio, output, original, options, work, job, progress);
            }
            if (!Files.isRegularFile(output) || Files.size(output) == 0) throw new MediaFailure("media");
            progress.update(Stage.SAVING, -1);
            String name = MediaRules.safeName(options.name, extension) + "." + extension;
            return OutputStore.publish(app, output, name, mime(extension), folder, job);
        } finally {
            EngineRuntime.deleteTree(work);
        }
    }

    private static void validate(Media media, Options options) throws MediaFailure {
        boolean video = options.mode == Mode.VIDEO || options.mode == Mode.CLIP_VIDEO;
        boolean audio = options.mode == Mode.AUDIO || options.mode == Mode.CLIP_AUDIO;
        if (media.trackUrl != null
                && (media.trackProvider != MusicTrack.Provider.SPOTIFY || !audio || media.trackAudio == null)) {
            throw new MediaFailure("trackAudioUnavailable");
        }
        if ((video || options.mode == Mode.FRAME) && !media.video || audio && !media.audio) {
            throw new MediaFailure("format");
        }
        if (video && !Arrays.asList("mp4", "mkv").contains(options.container)
                || audio && !Arrays.asList("mp3", "m4a", "flac").contains(options.container)
                || options.mode == Mode.COVER && (media.thumbnail == null
                || !Arrays.asList("source", "jpg").contains(options.container))
                || options.mode == Mode.FRAME && !"jpg".equals(options.container)) {
            throw new MediaFailure("format");
        }
        if (options.fps < 0 || options.fps > 120 || options.bitrate < 0 || options.bitrate > 100_000) {
            throw new MediaFailure("format");
        }
        if (options.mode == Mode.CLIP_VIDEO || options.mode == Mode.CLIP_AUDIO) {
            MediaRules.checkRange(options.start, options.end, media.duration);
        }
    }

    private void transcode(Path source, Path audio, Path result, JSONObject original, Options options,
            Path work, ProcessRunner.Job job, Progress progress) throws Exception {
        boolean frame = options.mode == Mode.FRAME;
        boolean clip = options.mode == Mode.CLIP_VIDEO || options.mode == Mode.CLIP_AUDIO;
        boolean audioOnly = options.mode == Mode.AUDIO || options.mode == Mode.CLIP_AUDIO;
        if (audioOnly && !hasTrack(original, "audio") || !audioOnly && !hasTrack(original, "video")) {
            throw new MediaFailure("format");
        }
        List<String> command = new ArrayList<>();
        if (clip) command.addAll(Arrays.asList("-ss", MediaRules.seconds(options.start)));
        input(command, source);
        if (audio != null) {
            if (clip) command.addAll(Arrays.asList("-ss", MediaRules.seconds(options.start)));
            input(command, audio);
        }
        if (clip) command.addAll(Arrays.asList("-t", MediaRules.seconds(options.end - options.start)));
        if (frame) {
            command.addAll(Arrays.asList("-map", "0:v:0", "-frames:v", "1", "-an", "-update", "1",
                    "-c:v", "mjpeg", "-q:v", "3"));
        } else if (audioOnly) {
            String encoder = "mp3".equals(options.container) ? "libmp3lame"
                    : "flac".equals(options.container) ? "flac" : "aac";
            command.addAll(Arrays.asList("-map", "0:a:0", "-vn", "-c:a", encoder));
            if (!"flac".equals(encoder)) {
                command.addAll(Arrays.asList("-b:a", (options.bitrate > 0 ? options.bitrate : 192) + "k"));
            }
        } else {
            boolean originalStreams = "mkv".equals(options.container) && !clip
                    && options.fps == 0 && options.bitrate == 0;
            command.addAll(Arrays.asList("-map", "0:v:0", "-map", audio == null ? "0:a:0?" : "1:a:0?"));
            if (originalStreams) {
                command.addAll(Arrays.asList("-c", "copy"));
            } else {
                command.addAll(Arrays.asList("-c:v", "libx264", "-preset", "veryfast", "-threads", "2",
                        "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k"));
                if (options.fps > 0) command.addAll(Arrays.asList("-vf", "fps=" + options.fps));
                if (options.bitrate > 0) command.addAll(Arrays.asList("-b:v", options.bitrate + "k"));
            }
            if ("mp4".equals(options.container)) command.addAll(Arrays.asList("-movflags", "+faststart"));
        }
        command.addAll(Arrays.asList("-progress", "pipe:1", "-stats_period", "0.3", result.toString()));
        Stage stage = clip ? Stage.TRIMMING : Stage.CONVERTING;
        progress.update(stage, -1);
        double length = clip ? options.end - options.start
                : positive(original.optJSONObject("format") == null ? 0
                : original.optJSONObject("format").optDouble("duration", 0));
        ffmpeg(command, work, job, line -> {
            if (line.startsWith("out_time_us=") && length > 0 && !frame) {
                double seconds = parse(line.substring("out_time_us=".length())) / 1_000_000;
                progress.update(stage, ratio(seconds / length));
            }
        });
        JSONObject verified = inspect(result.toString(), false, work, job);
        if (!hasTrack(verified, audioOnly ? "audio" : "video")) throw new MediaFailure("media");
    }

    private static void input(List<String> command, Path file) {
        command.addAll(Arrays.asList("-protocol_whitelist", "file,pipe", "-format_whitelist", DEMUXERS,
                "-i", file.toString()));
    }

    private Path download(String url, String selector, String stem, Path work, ProcessRunner.Job job,
            Progress progress, Stage stage) throws Exception {
        progress.update(stage, -1);
        List<String> args = new ArrayList<>(Arrays.asList("--no-simulate", "--no-quiet", "--newline", "--progress",
                "--progress-delta", "0.3", "--progress-template",
                "download:NGY:%(progress.downloaded_bytes)s:%(progress.total_bytes)s",
                "--print-to-file", "after_move:%(filepath)j", stem + ".receipt",
                "-f", selector, "-o", stem + ".%(ext)s"));
        extractor(url, args, work, job, TRANSFER_TIMEOUT, line -> {
            if (!line.startsWith("NGY:")) return;
            String[] values = line.substring(4).split(":", 2);
            double total = values.length > 1 ? parse(values[1]) : 0;
            progress.update(stage, total > 0 ? ratio(parse(values[0]) / total) : -1);
        });
        String receipt;
        try (InputStream input = Files.newInputStream(work.resolve(stem + ".receipt"))) {
            receipt = new String(EngineRuntime.readLimited(input, 32_768), StandardCharsets.UTF_8).trim();
        }
        String filename = new JSONArray("[" + receipt + "]").getString(0);
        Path file = work.resolve(filename).toRealPath();
        if (!file.startsWith(work.toRealPath()) || !Files.isRegularFile(file)) {
            throw new MediaFailure("media");
        }
        return file;
    }

    private String extractor(String url, List<String> options, Path work, ProcessRunner.Job job,
            int timeout, Consumer<String> listener) throws Exception {
        List<String> args = new ArrayList<>(Arrays.asList(runtime.extractor().getAbsolutePath(),
                "--ignore-config", "--no-plugin-dirs", "--no-cache-dir", "--no-cookies",
                "--no-cookies-from-browser", "--no-remote-components", "--no-js-runtimes",
                "--js-runtimes", "quickjs:" + runtime.bin("libqjs.so").getAbsolutePath(),
                "--color", "never", "--socket-timeout", "18", "--retries", "2",
                "--fragment-retries", "2", "--extractor-retries", "1", "--no-playlist"));
        args.addAll(options);
        args.add("--");
        args.add(url);
        return runner().run(runtime.bin("libpython.so"), args, runtime.environment(work.toFile()),
                work.toFile(), job, timeout, listener);
    }

    private JSONObject inspect(String input, boolean remote, Path work, ProcessRunner.Job job) throws Exception {
        List<String> args = Arrays.asList("-v", "error", "-protocol_whitelist",
                remote ? "http,https,tcp,tls" : "file,pipe", "-format_whitelist", DEMUXERS,
                "-rw_timeout", "6500000", "-show_format", "-show_streams", "-print_format", "json",
                "-i", input);
        String output = runner().run(runtime.bin("libffprobe.so"), args,
                runtime.environment(work.toFile()), work.toFile(), job, remote ? 12 : 25, null);
        return new JSONObject(output);
    }

    private void ffmpeg(List<String> options, Path work, ProcessRunner.Job job,
            Consumer<String> listener) throws Exception {
        List<String> command = new ArrayList<>(Arrays.asList("-hide_banner", "-loglevel", "error",
                "-nostdin", "-filter_threads", "1", "-y"));
        command.addAll(options);
        runner().run(runtime.bin("libffmpeg.so"), command, runtime.environment(work.toFile()),
                work.toFile(), job, TRANSFER_TIMEOUT, listener);
    }

    private ProcessRunner runner() {
        return new ProcessRunner(runtime.bin("libnextgeny_runner.so"));
    }

    private Path work() throws IOException {
        return Files.createTempDirectory(app.getCacheDir().toPath(), "media-");
    }

    private static void applyStreams(Media media, JSONObject data) {
        if (data.optJSONObject("format") != null) {
            media.duration = positive(data.optJSONObject("format").optDouble("duration", 0));
        }
        media.video = hasTrack(data, "video");
        media.audio = hasTrack(data, "audio");
        JSONArray streams = data.optJSONArray("streams");
        if (streams == null) return;
        for (int i = 0; i < streams.length(); i++) {
            JSONObject stream = streams.optJSONObject(i);
            if (stream != null && "video".equals(stream.optString("codec_type"))) {
                JSONObject disposition = stream.optJSONObject("disposition");
                if (disposition != null && disposition.optInt("attached_pic") == 1) continue;
                media.width = stream.optInt("width");
                media.height = stream.optInt("height");
                break;
            }
        }
    }

    private static boolean hasTrack(JSONObject media, String type) {
        JSONArray streams = media.optJSONArray("streams");
        if (streams == null) return false;
        for (int i = 0; i < streams.length(); i++) {
            JSONObject track = streams.optJSONObject(i);
            if (track != null && type.equals(track.optString("codec_type"))) {
                JSONObject disposition = track.optJSONObject("disposition");
                if (!"video".equals(type) || disposition == null || disposition.optInt("attached_pic") == 0) {
                    return true;
                }
            }
        }
        return false;
    }

    private static void addFormat(Media media, JSONObject data) {
        String id = text(data, "format_id");
        if (!MediaRules.formatId(id) || data.optBoolean("has_drm") || "mhtml".equals(data.optString("protocol"))) return;
        String videoCodec = text(data, "vcodec");
        String audioCodec = text(data, "acodec");
        boolean video = videoCodec != null && !"none".equals(videoCodec);
        boolean audio = audioCodec != null && !"none".equals(audioCodec);
        if (videoCodec == null && audioCodec == null) {
            String ext = data.optString("ext", "");
            video = Arrays.asList("mp4", "mkv", "mov", "webm", "avi", "ts").contains(ext);
            audio = video || Arrays.asList("m4a", "aac", "flac", "mp3", "opus", "ogg", "wav").contains(ext);
        }
        if (!video && !audio) return;
        media.formats.add(new Format(id, data.optInt("width"), data.optInt("height"),
                positive(data.optDouble("fps")), video, audio, positive(data.optDouble("abr"))));
        media.video |= video;
        media.audio |= audio;
    }

    private static Format bestAudio(List<Format> formats) {
        return formats.stream().filter(item -> item.audio && !item.video)
                .max(Comparator.comparingDouble(item -> item.audioRate))
                .orElseGet(() -> formats.stream().filter(item -> item.audio).findFirst().orElse(null));
    }

    private static Format selectedVideo(Media media, String id) {
        if (id != null) {
            for (Format item : media.formats) if (id.equals(item.id) && item.video) return item;
        }
        return media.formats.stream().filter(item -> item.video).findFirst().orElse(null);
    }

    private static byte[] image(String value, ProcessRunner.Job job) throws IOException, MediaFailure {
        URI uri;
        try {
            uri = MediaRules.httpUri(value);
        } catch (IllegalArgumentException error) {
            throw new MediaFailure("image");
        }
        for (int i = 0; i < 5; i++) {
            job.check();
            HttpURLConnection response = (HttpURLConnection) uri.toURL().openConnection();
            response.setConnectTimeout(8_000);
            response.setReadTimeout(10_000);
            response.setInstanceFollowRedirects(false);
            response.setRequestProperty("User-Agent", "nextgenY/0.1");
            try {
                int status = response.getResponseCode();
                if (status >= 300 && status < 400) {
                    String redirected = response.getHeaderField("Location");
                    if (redirected == null) throw new IOException("Redirect");
                    URI next = MediaRules.httpUri(uri.resolve(redirected).toString());
                    if ("https".equalsIgnoreCase(uri.getScheme()) && !"https".equalsIgnoreCase(next.getScheme())) {
                        throw new IOException("Redirect");
                    }
                    uri = next;
                    continue;
                }
                if (status < 200 || status >= 300 || response.getContentLengthLong() > MAX_IMAGE) {
                    throw new IOException("Image");
                }
                try (InputStream input = response.getInputStream()) {
                    byte[] bytes = EngineRuntime.readLimited(input, MAX_IMAGE);
                    job.check();
                    return bytes;
                }
            } finally {
                response.disconnect();
            }
        }
        throw new IOException("Redirect");
    }

    private static Bitmap decodeSmall(byte[] data) {
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(data, 0, data.length, options);
        int max = Math.max(options.outWidth, options.outHeight);
        int downsample = 1;
        while (max / downsample > 1080 && downsample < 64) downsample *= 2;
        options.inSampleSize = downsample;
        options.inJustDecodeBounds = false;
        return max > 0 ? BitmapFactory.decodeByteArray(data, 0, data.length, options) : null;
    }

    private static String imageExtension(byte[] data) throws MediaFailure {
        if (data.length < 16) throw new MediaFailure("image");
        if (data[0] == (byte) 0xff && data[1] == (byte) 0xd8 && data[2] == (byte) 0xff) return "jpg";
        String header = new String(data, 0, 16, StandardCharsets.ISO_8859_1);
        if (header.startsWith("\u0089PNG\r\n\u001A\n")) return "png";
        if (header.startsWith("RIFF") && header.substring(8, 12).equals("WEBP")) return "webp";
        if (header.startsWith("GIF8")) return "gif";
        throw new MediaFailure("image");
    }

    private String displayName(Uri uri) {
        try (var cursor = app.getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME},
                null, null, null)) {
            return cursor != null && cursor.moveToFirst() ? cursor.getString(0) : "media";
        } catch (RuntimeException error) {
            return "media";
        }
    }

    static void copy(InputStream source, OutputStream target, ProcessRunner.Job job)
            throws IOException, MediaFailure {
        byte[] buffer = new byte[65_536];
        int read;
        while ((read = source.read(buffer)) >= 0) {
            job.check();
            target.write(buffer, 0, read);
        }
        job.check();
    }

    static String mime(String extension) {
        switch (extension.toLowerCase(Locale.ROOT)) {
            case "mp4": return "video/mp4";
            case "mkv": return "video/x-matroska";
            case "mp3": return "audio/mpeg";
            case "m4a": return "audio/mp4";
            case "flac": return "audio/flac";
            case "png": return "image/png";
            case "webp": return "image/webp";
            case "gif": return "image/gif";
            default: return "image/jpeg";
        }
    }

    private static String text(JSONObject object, String key) {
        return object.isNull(key) ? null : object.optString(key);
    }

    private static double parse(String value) {
        try {
            return value == null ? 0 : positive(Double.parseDouble(value));
        } catch (NumberFormatException error) {
            return 0;
        }
    }

    private static double positive(double value) {
        return Double.isFinite(value) && value > 0 ? value : 0;
    }

    private static double ratio(double value) {
        return Math.min(Math.max(value, 0), 1);
    }
}
