package io.nextgeny.android;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.InputMethodManager;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.TextView;
import android.widget.Toast;
import android.window.OnBackInvokedDispatcher;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

public final class MainActivity extends Activity {
    private static final int OPEN_MEDIA = 20;
    private static final int CHOOSE_FOLDER = 21;
    private static final int DOWNLOAD_PAGE = 0;
    private static final int FILES_PAGE = 1;
    private static final int SETTINGS_PAGE = 2;
    private static final int MAX_HISTORY = 40;

    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private SharedPreferences preferences;
    private Context language;
    private MediaEngine engine;
    private MediaEngine.Media media;
    private MediaEngine.Media trackOriginal;
    private List<MediaEngine.Media> trackVersions;
    private boolean trackVersionsOpen;
    private ScrollView pageScroll;
    private MediaEngine.Mode mode = MediaEngine.Mode.VIDEO;
    private ProcessRunner.Job busy;
    private WaveView wave;
    private TextView status;
    private ProgressBar bar;
    private JSONArray files;
    private Uri outputFolder;
    private String url = "";
    private String filename = "";
    private String quality;
    private String videoFormat = "mp4";
    private String audioFormat = "mp3";
    private String imageFormat = "source";
    private String clipStart = "0";
    private String clipEnd = "";
    private String videoRate = "";
    private String audioRate = "";
    private int fps = 0;
    private int page;
    private int statusLabel;
    private int errorLabel;
    private double ratio = -1;
    private boolean analyzing;
    private boolean systemLight;

    private int bg;
    private int surface;
    private int raised;
    private int border;
    private int text;
    private int muted;
    private int accent;
    private int ink;

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        preferences = getSharedPreferences("nextgeny", MODE_PRIVATE);
        engine = new MediaEngine(this);
        files = readFiles();
        String selected = preferences.getString("outputFolder", "");
        if (!selected.isEmpty()) outputFolder = Uri.parse(selected);
        if (saved != null) {
            url = saved.getString("url", "");
            page = saved.getInt("page", DOWNLOAD_PAGE);
        }
        acceptSharedLink(getIntent());
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
        }
        render();
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        acceptSharedLink(intent);
        render();
    }

    @Override public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        render();
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putString("url", url);
        state.putInt("page", page);
    }

    @SuppressWarnings("deprecation")
    @Override public void onBackPressed() {
        back();
    }

    private void back() {
        if (page != DOWNLOAD_PAGE) {
            page = DOWNLOAD_PAGE;
            render();
        } else if (busy != null) {
            new AlertDialog.Builder(this).setTitle(tr(R.string.cancel_title))
                    .setNegativeButton(tr(R.string.keep_waiting), null)
                    .setPositiveButton(tr(R.string.cancel), (dialog, which) -> {
                        if (busy != null) busy.cancel();
                    }).show();
        } else {
            finish();
        }
    }

    @Override protected void onDestroy() {
        if (busy != null) busy.cancel();
        worker.shutdownNow();
        super.onDestroy();
    }

    private void acceptSharedLink(Intent intent) {
        if (intent == null || !Intent.ACTION_SEND.equals(intent.getAction())) return;
        String value = intent.getStringExtra(Intent.EXTRA_TEXT);
        if (value == null) return;
        url = firstLink(value);
        page = DOWNLOAD_PAGE;
        if (busy == null) media = null;
    }

    private void render() {
        chooseAppearance();
        LinearLayout shell = column();
        shell.setBackgroundColor(bg);
        shell.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                var bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                var keyboard = insets.getInsets(WindowInsets.Type.ime());
                view.setPadding(bars.left, bars.top, bars.right, Math.max(bars.bottom, keyboard.bottom));
            } else {
                view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                        insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            }
            return insets;
        });

        LinearLayout header = row();
        header.setPadding(dp(20), dp(9), dp(20), dp(10));
        header.setGravity(Gravity.CENTER_VERTICAL);
        ImageView icon = new ImageView(this);
        icon.setImageResource(R.drawable.nextgeny);
        header.addView(icon, new LinearLayout.LayoutParams(dp(32), dp(32)));
        TextView brand = label("nextgenY", 22, text, true);
        LinearLayout.LayoutParams wordmark = new LinearLayout.LayoutParams(0, -2, 1);
        wordmark.leftMargin = dp(10);
        header.addView(brand, wordmark);
        wave = new WaveView(this);
        wave.colors(accent, ink, raised, text);
        header.addView(wave, new LinearLayout.LayoutParams(dp(38), dp(38)));
        shell.addView(header);
        line(shell);

        ScrollView scroll = new ScrollView(this);
        pageScroll = scroll;
        scroll.setFillViewport(true);
        scroll.setClipToPadding(false);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout body = column();
        body.setPadding(dp(20), dp(20), dp(20), dp(18));
        scroll.addView(body, new ScrollView.LayoutParams(-1, -2));
        shell.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
        status = null;
        bar = null;
        if (page == FILES_PAGE) {
            buildFiles(body);
        } else if (page == SETTINGS_PAGE) {
            buildSettings(body);
        } else {
            buildDownload(body);
        }

        line(shell);
        LinearLayout tabs = row();
        tabs.setPadding(dp(12), dp(6), dp(12), dp(7));
        tabs.setBackgroundColor(surface);
        tab(tabs, R.string.tab_download, DOWNLOAD_PAGE);
        tab(tabs, R.string.tab_files, FILES_PAGE);
        tab(tabs, R.string.tab_settings, SETTINGS_PAGE);
        shell.addView(tabs);
        setContentView(shell);
        shell.requestApplyInsets();
        if (Build.VERSION.SDK_INT >= 30) {
            shell.post(() -> {
                WindowInsetsController controller = shell.getWindowInsetsController();
                if (controller == null) return;
                int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                        | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(systemLight ? mask : 0, mask);
            });
        }
        updateProgress();
    }

    private void buildDownload(LinearLayout body) {
        heading(body, R.string.download_title);
        add(body, label(tr(R.string.link_intro), 14, muted, false), 6, 19);
        add(body, label(tr(R.string.link_label), 12, muted, true), 0, 5);
        EditText link = edit(url, tr(R.string.link_hint), InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        link.setContentDescription(tr(R.string.link_label));
        watch(link, value -> url = value);
        body.addView(link, new LinearLayout.LayoutParams(-1, -2));

        LinearLayout actions = row();
        weighted(actions, button(tr(R.string.paste), false, this::paste), 0);
        weighted(actions, button(tr(R.string.analyze), true, this::analyze), 8);
        add(body, actions, 8, 6);

        Button local = button(tr(R.string.open_file), false, this::selectMedia);
        local.setEnabled(busy == null);
        add(body, local, 4, 10);

        if (errorLabel != 0) {
            add(body, label(tr(errorLabel), 13, systemLight ? Color.rgb(146, 38, 31) : Color.rgb(250, 170, 154),
                    false), 6, 10);
        }
        if (busy != null || statusLabel != 0) addStatus(body);
        if (media != null) {
            if (media.trackUrl != null) buildMusicTrack(body, media);
            else buildMediaSummary(body);
            if (media.trackUrl == null || media.trackAudio != null) buildMedia(body);
        }
        credit(body);
    }

    private void addStatus(LinearLayout body) {
        LinearLayout statusCard = card();
        status = label("", 13, text, true);
        statusCard.addView(status);
        if (busy != null) {
            bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
            bar.setMax(1000);
            bar.setProgressTintList(ColorStateList.valueOf(accent));
            bar.setIndeterminateTintList(ColorStateList.valueOf(accent));
            add(statusCard, bar, 7, 5);
            add(statusCard, button(tr(R.string.cancel), false, () -> {
                if (busy != null) busy.cancel();
            }), 5, 0);
        }
        add(body, statusCard, 6, 8);
    }

    private void buildMediaSummary(LinearLayout body) {
        LinearLayout card = card();
        if (media.image != null) {
            ImageView image = new ImageView(this);
            image.setImageBitmap(media.image);
            image.setScaleType(ImageView.ScaleType.FIT_CENTER);
            image.setContentDescription(tr(R.string.cover));
            card.addView(image, new LinearLayout.LayoutParams(-1, dp(146)));
        }
        add(card, label(tr(media.local == null ? R.string.source : R.string.local_file), 11, accent, true), 7, 3);
        TextView title = label(media.title, 17, text, true);
        title.setMaxLines(3);
        card.addView(title);
        String info = metadataLabel();
        if (!info.isEmpty()) add(card, label(info, 12, muted, false), 5, 0);
        add(body, card, 10, 12);
    }

    private void buildMedia(LinearLayout body) {
        HorizontalScrollView modes = new HorizontalScrollView(this);
        modes.setHorizontalScrollBarEnabled(false);
        LinearLayout choices = row();
        if (media.trackUrl == null) modeButton(choices, R.string.video, MediaEngine.Mode.VIDEO, media.video);
        modeButton(choices, R.string.audio, MediaEngine.Mode.AUDIO, media.audio);
        if (media.trackUrl == null) {
            modeButton(choices, media.thumbnail != null ? R.string.cover : R.string.frame,
                    media.thumbnail != null ? MediaEngine.Mode.COVER : MediaEngine.Mode.FRAME,
                    media.thumbnail != null || media.video);
        }
        modeButton(choices, R.string.clip, media.video ? MediaEngine.Mode.CLIP_VIDEO : MediaEngine.Mode.CLIP_AUDIO,
                (media.video || media.audio) && media.duration > 0);
        modes.addView(choices);
        add(body, modes, 0, 14);

        if (mode == MediaEngine.Mode.CLIP_VIDEO || mode == MediaEngine.Mode.CLIP_AUDIO) {
            if (media.trackUrl == null) {
                LinearLayout types = row();
                modeButton(types, R.string.video_clip, MediaEngine.Mode.CLIP_VIDEO, media.video);
                modeButton(types, R.string.audio_clip, MediaEngine.Mode.CLIP_AUDIO, media.audio);
                add(body, types, 0, 10);
            }
            LinearLayout times = row();
            LinearLayout start = column();
            LinearLayout end = column();
            field(start, R.string.start, edit(clipStart, tr(R.string.start_hint), InputType.TYPE_CLASS_TEXT),
                    value -> clipStart = value);
            field(end, R.string.end, edit(clipEnd, tr(R.string.time_example), InputType.TYPE_CLASS_TEXT),
                    value -> clipEnd = value);
            weighted(times, start, 0);
            weighted(times, end, 8);
            add(body, times, 0, 7);
        }

        boolean video = mode == MediaEngine.Mode.VIDEO || mode == MediaEngine.Mode.CLIP_VIDEO;
        boolean audio = mode == MediaEngine.Mode.AUDIO || mode == MediaEngine.Mode.CLIP_AUDIO;
        if (video && !media.formats.isEmpty()) {
            ArrayList<String> ids = new ArrayList<>();
            ArrayList<String> names = new ArrayList<>();
            ids.add("");
            names.add(tr(R.string.best));
            for (MediaEngine.Format item : media.formats) {
                if (item.video && item.height > 0) {
                    ids.add(item.id);
                    names.add(item.width > 0 ? item.width + " × " + item.height
                            + (item.fps > 0 ? " · " + formatFps(item.fps) + " fps" : "") : item.height + "p");
                }
            }
            if (ids.size() > 1) spinner(body, R.string.source_quality, names,
                    Math.max(0, ids.indexOf(quality == null ? "" : quality)),
                    index -> quality = ids.get(index).isEmpty() ? null : ids.get(index));
        }
        if (video) {
            List<String> values = Arrays.asList("mp4", "mkv");
            spinner(body, R.string.format, Arrays.asList("MP4 · H.264", "MKV"), Math.max(0, values.indexOf(videoFormat)),
                    index -> videoFormat = values.get(index));
            spinner(body, R.string.fps, Arrays.asList(tr(R.string.source_fps), "24", "30", "60"),
                    fps == 24 ? 1 : fps == 30 ? 2 : fps == 60 ? 3 : 0,
                    index -> fps = index == 1 ? 24 : index == 2 ? 30 : index == 3 ? 60 : 0);
            field(body, R.string.bitrate, edit(videoRate, tr(R.string.auto), InputType.TYPE_CLASS_NUMBER),
                    value -> videoRate = value);
        } else if (audio) {
            List<String> values = Arrays.asList("mp3", "m4a", "flac");
            spinner(body, R.string.format, Arrays.asList("MP3", "M4A · AAC", "FLAC"), Math.max(0, values.indexOf(audioFormat)),
                    index -> {
                        boolean oldLossless = "flac".equals(audioFormat);
                        audioFormat = values.get(index);
                        if (oldLossless != "flac".equals(audioFormat)) render();
                    });
            if (!"flac".equals(audioFormat)) {
                field(body, R.string.bitrate, edit(audioRate, "192", InputType.TYPE_CLASS_NUMBER),
                        value -> audioRate = value);
            }
        } else if (mode == MediaEngine.Mode.COVER) {
            spinner(body, R.string.format, Arrays.asList(tr(R.string.original_image), "JPEG"),
                    "jpg".equals(imageFormat) ? 1 : 0, index -> imageFormat = index == 0 ? "source" : "jpg");
        }
        field(body, R.string.file_name, edit(filename, tr(R.string.ready_name), InputType.TYPE_CLASS_TEXT),
                value -> filename = value);
        Button save = button(tr(saveText()), true, this::save);
        save.setEnabled(busy == null);
        add(body, save, 9, 5);
    }

    private void buildMusicTrack(LinearLayout body, MediaEngine.Media track) {
        LinearLayout card = card();
        if (track.trackProvider == MusicTrack.Provider.SPOTIFY) {
            ImageView logo = new ImageView(this);
            logo.setImageResource(systemLight ? R.drawable.spotify_logo_black : R.drawable.spotify_logo_white);
            logo.setScaleType(ImageView.ScaleType.FIT_CENTER);
            logo.setContentDescription("Spotify");
            LinearLayout.LayoutParams dimensions = new LinearLayout.LayoutParams(dp(84), dp(28));
            dimensions.bottomMargin = dp(8);
            card.addView(logo, dimensions);
        } else {
            String provider = track.trackProvider == MusicTrack.Provider.YANDEX ? tr(R.string.yandex_music) : "Lane";
            add(card, label(provider, 12, muted, true), 0, 6);
        }
        if (!track.title.isEmpty()) add(card, label(track.title, 17, text, true), 0, 4);
        String info = metadataLabel();
        if (!info.isEmpty()) add(card, label(info, 13, muted, false), 0, 5);
        if (track.title.isEmpty() || track.trackProvider == MusicTrack.Provider.SPOTIFY) {
            String availability = track.trackAudio == null
                    ? tr(track.title.isEmpty() ? R.string.track_details_unavailable : R.string.track_audio_unavailable)
                    : language.getString(R.string.track_audio_source, track.trackAudio.provider().label);
            add(card, label(availability, 13, muted, false), 4, 0);
        }
        add(card, button(tr(R.string.open_track), false, () -> openMusicLink(track.trackUrl)), 10, 0);
        if (track.trackAudio != null) {
            if (!track.trackAudio.title().equals(track.title)) {
                add(card, label(track.trackAudio.title(), 13, muted, false), 4, 0);
            }
            add(card, button(tr(R.string.open_audio_source), false,
                    () -> openMusicLink(track.trackAudio.url().toString())), 6, 0);
        }
        if (MusicTrack.searchable(track.trackProvider, track.trackDetails)) {
            Button versions = button(tr(R.string.other_versions), trackVersionsOpen, this::toggleTrackVersions);
            versions.setEnabled(busy == null);
            add(card, versions, 6, 0);
            if (trackVersionsOpen && trackVersions != null) addTrackVersions(card, track);
        }
        add(body, card, 10, 12);
    }

    private void addTrackVersions(LinearLayout card, MediaEngine.Media track) {
        if (trackVersions.isEmpty()) {
            add(card, label(tr(R.string.no_other_versions), 13, muted, false), 9, 0);
            return;
        }
        for (MediaEngine.Media version : trackVersions) {
            MusicTrack.Audio recording = version.trackAudio;
            add(card, label(recording.title(), 14, text, true), 12, 3);
            add(card, label(recording.provider().label + " · " + durationLabel(version.duration),
                    12, muted, false), 0, 4);
            LinearLayout actions = row();
            weighted(actions, button(tr(R.string.open), false,
                    () -> openMusicLink(recording.url().toString())), 0);
            boolean selected = track == version;
            Button choose = button(tr(selected ? R.string.version_selected : R.string.choose_version),
                    selected, () -> chooseTrackVersion(version));
            choose.setEnabled(busy == null && !selected);
            weighted(actions, choose, 8);
            card.addView(actions);
        }
        if (trackOriginal.trackAudio != null) {
            Button restore = button(tr(R.string.automatic_version), false, () -> chooseTrackVersion(trackOriginal));
            restore.setEnabled(busy == null && track != trackOriginal);
            add(card, restore, 8, 0);
        }
    }

    private void toggleTrackVersions() {
        if (busy != null) return;
        trackVersionsOpen = !trackVersionsOpen;
        if (!trackVersionsOpen || trackVersions != null) {
            renderTrackOptions();
            return;
        }
        MediaEngine.Media original = trackOriginal;
        ProcessRunner.Job operation = begin(R.string.searching_versions, false);
        worker.execute(() -> {
            try {
                List<MediaEngine.Media> versions = engine.trackVersions(original, operation);
                runOnUiThread(() -> finishTrackSearch(operation, versions, null));
            } catch (Exception error) {
                runOnUiThread(() -> finishTrackSearch(operation, null, error));
            }
        });
    }

    private void finishTrackSearch(ProcessRunner.Job operation, List<MediaEngine.Media> versions, Exception error) {
        if (busy != operation || isDestroyed()) return;
        busy = null;
        statusLabel = 0;
        errorLabel = error == null ? 0 : message(error);
        trackVersions = versions;
        trackVersionsOpen = error == null;
        renderTrackOptions();
    }

    private void chooseTrackVersion(MediaEngine.Media version) {
        if (busy != null || media == version) return;
        if (!media.audio) {
            mode = MediaEngine.Mode.AUDIO;
            filename = version.title;
        }
        media = version;
        try {
            if (clipEnd.isEmpty() || MediaRules.time(clipStart) >= version.duration) {
                clipStart = "0";
                clipEnd = MediaRules.timeText(Math.min(version.duration, 30));
            } else if (MediaRules.time(clipEnd) > version.duration) {
                clipEnd = MediaRules.timeText(version.duration);
            }
        } catch (IllegalArgumentException invalidTime) {
            // Keep the user's entry available for correction.
        }
        renderTrackOptions();
    }

    private void renderTrackOptions() {
        int position = pageScroll.getScrollY();
        render();
        ScrollView current = pageScroll;
        current.post(() -> current.scrollTo(0, position));
    }

    private void openMusicLink(String url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (android.content.ActivityNotFoundException unavailable) {
            Toast.makeText(this, tr(R.string.open_track_failed), Toast.LENGTH_LONG).show();
        }
    }

    private void buildFiles(LinearLayout body) {
        heading(body, R.string.files_title);
        if (files.length() == 0) add(body, label(tr(R.string.files_empty), 14, muted, false), 8, 0);
        for (int i = 0; i < files.length(); i++) {
            JSONObject file = files.optJSONObject(i);
            if (file == null) continue;
            LinearLayout card = card();
            TextView name = label(file.optString("name", "media"), 15, text, true);
            name.setMaxLines(2);
            card.addView(name);
            add(card, label(formatBytes(file.optLong("bytes")), 12, muted, false), 4, 7);
            LinearLayout buttons = row();
            weighted(buttons, button(tr(R.string.open), true, () -> openResult(file, false)), 0);
            weighted(buttons, button(tr(R.string.share), false, () -> openResult(file, true)), 7);
            card.addView(buttons);
            Button forget = button(tr(R.string.forget), false, () -> {
                JSONArray updated = new JSONArray();
                for (int j = 0; j < files.length(); j++) {
                    JSONObject item = files.optJSONObject(j);
                    if (item != null && !file.optString("uri").equals(item.optString("uri"))) updated.put(item);
                }
                writeFiles(updated);
                render();
            });
            add(card, forget, 7, 1);
            add(body, card, 9, 4);
        }
    }

    private void buildSettings(LinearLayout body) {
        heading(body, R.string.settings_title);
        String current = preferences.getString("theme", "dark");
        spinner(body, R.string.theme, Arrays.asList(tr(R.string.dark), tr(R.string.light), tr(R.string.system)),
                "light".equals(current) ? 1 : "system".equals(current) ? 2 : 0, index -> {
                    String value = index == 1 ? "light" : index == 2 ? "system" : "dark";
                    if (!value.equals(preferences.getString("theme", "dark"))) {
                        preferences.edit().putString("theme", value).apply();
                        render();
                    }
                });
        String currentLanguage = preferences.getString("language", "ru");
        spinner(body, R.string.language, Arrays.asList(tr(R.string.language_ru), tr(R.string.language_en)),
                "en".equals(currentLanguage) ? 1 : 0, index -> {
                    String value = index == 1 ? "en" : "ru";
                    if (!value.equals(preferences.getString("language", "ru"))) {
                        preferences.edit().putString("language", value).apply();
                        render();
                    }
                });
        LinearLayout folder = card();
        folder.addView(label(tr(R.string.destination), 14, text, true));
        add(folder, label(tr(outputFolder == null ? R.string.default_folder : R.string.custom_folder),
                13, muted, false), 5, 8);
        folder.addView(button(tr(R.string.choose_folder), false, this::selectFolder));
        if (outputFolder != null) {
            add(folder, button(tr(R.string.use_downloads), false, () -> {
                Uri prior = outputFolder;
                outputFolder = null;
                preferences.edit().remove("outputFolder").apply();
                try {
                    getContentResolver().releasePersistableUriPermission(prior,
                            Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                } catch (SecurityException ignored) {
                    // The previous folder grant may already have been revoked.
                }
                render();
            }), 6, 0);
        }
        add(body, folder, 12, 10);
        add(body, label(language.getString(R.string.version, BuildConfig.VERSION_NAME), 12, muted, false), 8, 3);
        add(body, label(tr(R.string.about_engine), 12, muted, false), 2, 0);
        credit(body);
    }

    private void credit(LinearLayout body) {
        TextView marker = label(tr(R.string.telegram), 11, muted, false);
        marker.setTextIsSelectable(true);
        marker.setGravity(Gravity.END);
        add(body, marker, 16, 0);
    }

    private void analyze() {
        if (busy != null) return;
        String submitted = url.trim();
        try {
            MediaRules.httpUri(submitted);
        } catch (IllegalArgumentException invalid) {
            errorLabel = R.string.invalid_url;
            render();
            return;
        }
        hideKeyboard();
        ProcessRunner.Job operation = begin(R.string.status_analyze, true);
        worker.execute(() -> {
            try {
                MediaEngine.Media result = engine.analyze(submitted, operation);
                runOnUiThread(() -> applyMedia(operation, result));
            } catch (Exception error) {
                runOnUiThread(() -> fail(operation, error));
            }
        });
    }

    private void applyMedia(ProcessRunner.Job operation, MediaEngine.Media result) {
        if (busy != operation || isDestroyed()) return;
        busy = null;
        analyzing = false;
        statusLabel = 0;
        media = result;
        trackOriginal = result.trackUrl == null ? null : result;
        trackVersions = null;
        trackVersionsOpen = false;
        mode = result.video ? MediaEngine.Mode.VIDEO : result.audio ? MediaEngine.Mode.AUDIO : MediaEngine.Mode.COVER;
        quality = null;
        filename = result.title;
        clipStart = "0";
        clipEnd = result.duration > 0 ? MediaRules.timeText(Math.min(result.duration, 30)) : "";
        render();
    }

    private void save() {
        if (busy != null || media == null || media.trackUrl != null && media.trackAudio == null) return;
        if (media.url != null) {
            try {
                if (!MediaRules.httpUri(url).toString().equals(media.url)) {
                    analyze();
                    return;
                }
            } catch (IllegalArgumentException invalid) {
                errorLabel = R.string.invalid_url;
                render();
                return;
            }
        }
        MediaEngine.Options options = new MediaEngine.Options();
        options.mode = mode;
        options.name = filename;
        options.quality = quality;
        options.fps = fps;
        try {
            if (mode == MediaEngine.Mode.CLIP_VIDEO || mode == MediaEngine.Mode.CLIP_AUDIO) {
                options.start = MediaRules.time(clipStart);
                options.end = MediaRules.time(clipEnd);
                MediaRules.checkRange(options.start, options.end, media.duration);
            }
            if (mode == MediaEngine.Mode.VIDEO || mode == MediaEngine.Mode.CLIP_VIDEO) {
                options.container = videoFormat;
                options.bitrate = parseBitrate(videoRate, 64, 100_000);
            } else if (mode == MediaEngine.Mode.AUDIO || mode == MediaEngine.Mode.CLIP_AUDIO) {
                options.container = audioFormat;
                options.bitrate = "flac".equals(audioFormat) ? 0 : parseBitrate(audioRate, 32, 320);
            } else {
                options.container = mode == MediaEngine.Mode.FRAME ? "jpg" : imageFormat;
            }
        } catch (IllegalArgumentException error) {
            errorLabel = "invalidTime".equals(error.getMessage()) ? R.string.invalid_time : R.string.media_error;
            render();
            return;
        }
        hideKeyboard();
        MediaEngine.Media input = media;
        Uri destination = outputFolder;
        ProcessRunner.Job operation = begin(R.string.status_save, false);
        worker.execute(() -> {
            try {
                MediaEngine.Saved saved = engine.save(input, options, destination, operation,
                        (stage, value) -> runOnUiThread(() -> setProgress(operation, stage, value)));
                runOnUiThread(() -> done(operation, saved));
            } catch (Exception error) {
                runOnUiThread(() -> fail(operation, error));
            }
        });
    }

    private static int parseBitrate(String text, int low, int high) {
        if (text.trim().isEmpty()) return 0;
        int value = Integer.parseInt(text.trim());
        if (value < low || value > high) throw new IllegalArgumentException("rate");
        return value;
    }

    private ProcessRunner.Job begin(int label, boolean analysis) {
        busy = new ProcessRunner.Job();
        errorLabel = 0;
        statusLabel = label;
        analyzing = analysis;
        ratio = -1;
        if (label == R.string.searching_versions) renderTrackOptions();
        else render();
        return busy;
    }

    private void setProgress(ProcessRunner.Job operation, MediaEngine.Stage stage, double value) {
        if (busy != operation || isDestroyed()) return;
        switch (stage) {
            case DOWNLOAD: statusLabel = R.string.status_download; break;
            case DOWNLOAD_AUDIO: statusLabel = R.string.status_audio; break;
            case CONVERTING: statusLabel = R.string.status_convert; break;
            case TRIMMING: statusLabel = R.string.status_trim; break;
            case ANALYZING: statusLabel = R.string.status_analyze; break;
            default: statusLabel = R.string.status_save;
        }
        ratio = value;
        updateProgress();
    }

    private void updateProgress() {
        if (status != null) {
            status.setText(statusLabel == 0 ? "" : tr(statusLabel)
                    + (busy != null && ratio >= 0 ? " · " + Math.round(ratio * 100) + "%" : ""));
        }
        if (bar != null) {
            bar.setIndeterminate(ratio < 0);
            if (ratio >= 0) bar.setProgress((int) Math.round(ratio * 1000), true);
        }
        if (wave != null) wave.display(busy != null ? 1 : statusLabel == R.string.status_saved ? 2 : 0, ratio);
    }

    private void done(ProcessRunner.Job operation, MediaEngine.Saved saved) {
        if (busy != operation || isDestroyed()) return;
        busy = null;
        statusLabel = R.string.status_saved;
        ratio = 1;
        try {
            JSONObject file = new JSONObject();
            file.put("uri", saved.uri.toString());
            file.put("name", saved.name);
            file.put("type", saved.mime);
            file.put("bytes", saved.bytes);
            JSONArray current = new JSONArray();
            current.put(file);
            for (int i = 0; i < Math.min(files.length(), MAX_HISTORY - 1); i++) current.put(files.optJSONObject(i));
            writeFiles(current);
        } catch (JSONException ignored) {
            // A metadata failure cannot undo media already committed to storage.
        }
        render();
    }

    private void fail(ProcessRunner.Job operation, Exception cause) {
        if (busy != operation || isDestroyed()) return;
        busy = null;
        statusLabel = 0;
        errorLabel = message(cause);
        if (analyzing) media = null;
        analyzing = false;
        render();
    }

    private static int message(Exception error) {
        if (error instanceof MediaFailure) {
            switch (((MediaFailure) error).code) {
                case "cancelled": return R.string.cancelled;
                case "invalidUrl": return R.string.invalid_url;
                case "unsupported": return R.string.unsupported;
                case "access": return R.string.access;
                case "unavailable": return R.string.unavailable;
                case "image": return R.string.image_error;
                case "space": return R.string.space_error;
                case "timeout": return R.string.timeout_error;
                case "connection": return R.string.source_connection_error;
                case "playlist": return R.string.playlist_error;
                case "trackLink": return R.string.track_link_error;
                case "trackLookup": return R.string.track_lookup_error;
                case "trackAudioUnavailable": return R.string.track_audio_unavailable;
                case "metadata": return R.string.metadata_error;
                case "write": return R.string.network_error;
                case "media":
                case "format": return R.string.media_error;
                default: return R.string.engine_error;
            }
        }
        if (error instanceof IllegalArgumentException && "invalidTime".equals(error.getMessage())) {
            return R.string.invalid_time;
        }
        if (error instanceof JSONException) return R.string.metadata_error;
        if (error instanceof java.io.IOException || error instanceof SecurityException) return R.string.network_error;
        return R.string.engine_error;
    }

    private void paste() {
        ClipboardManager board = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
        ClipData clip = board.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) return;
        CharSequence value = clip.getItemAt(0).coerceToText(this);
        if (value == null) return;
        url = firstLink(value.toString());
        if (busy == null) media = null;
        render();
    }

    private static String firstLink(String value) {
        java.util.regex.Matcher matcher = java.util.regex.Pattern.compile("(?i)https?://[^\\s<>\"]+").matcher(value);
        return matcher.find() ? matcher.group() : value.trim();
    }

    private void selectMedia() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"video/*", "audio/*"});
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        startActivityForResult(intent, OPEN_MEDIA);
    }

    private void selectFolder() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        startActivityForResult(intent, CHOOSE_FOLDER);
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (result != RESULT_OK || data == null || data.getData() == null) return;
        Uri item = data.getData();
        if (request == CHOOSE_FOLDER) {
            try {
                int flags = data.getFlags()
                        & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                getContentResolver().takePersistableUriPermission(item, flags);
                Uri prior = outputFolder;
                outputFolder = item;
                preferences.edit().putString("outputFolder", item.toString()).apply();
                if (prior != null && !prior.equals(item)) {
                    try {
                        getContentResolver().releasePersistableUriPermission(prior,
                                Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                    } catch (SecurityException ignored) {
                        // A document provider can revoke an earlier grant at any time.
                    }
                }
                render();
            } catch (SecurityException error) {
                Toast.makeText(this, tr(R.string.network_error), Toast.LENGTH_LONG).show();
            }
        } else if (request == OPEN_MEDIA && busy == null) {
            page = DOWNLOAD_PAGE;
            ProcessRunner.Job operation = begin(R.string.status_analyze, true);
            worker.execute(() -> {
                try {
                    MediaEngine.Media local = engine.analyzeLocal(item, operation);
                    runOnUiThread(() -> applyMedia(operation, local));
                } catch (Exception error) {
                    runOnUiThread(() -> fail(operation, error));
                }
            });
        }
    }

    private void openResult(JSONObject file, boolean share) {
        Uri uri = Uri.parse(file.optString("uri"));
        if (!"content".equals(uri.getScheme())) return;
        Intent intent = new Intent(share ? Intent.ACTION_SEND : Intent.ACTION_VIEW);
        if (share) {
            intent.setType(file.optString("type", "*/*"));
            intent.putExtra(Intent.EXTRA_STREAM, uri);
        } else {
            intent.setDataAndType(uri, file.optString("type", "*/*"));
        }
        intent.setClipData(ClipData.newUri(getContentResolver(), null, uri));
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try {
            startActivity(share ? Intent.createChooser(intent, tr(R.string.share)) : intent);
        } catch (RuntimeException error) {
            Toast.makeText(this, tr(R.string.file_missing), Toast.LENGTH_LONG).show();
        }
    }

    private JSONArray readFiles() {
        try {
            return new JSONArray(preferences.getString("files", "[]"));
        } catch (JSONException invalid) {
            return new JSONArray();
        }
    }

    private void writeFiles(JSONArray values) {
        files = values;
        preferences.edit().putString("files", values.toString()).apply();
    }

    private String metadataLabel() {
        ArrayList<String> parts = new ArrayList<>();
        if (media.author != null && !media.author.trim().isEmpty()) parts.add(media.author);
        if (media.width > 0 && media.height > 0) parts.add(media.width + " × " + media.height);
        if (media.duration > 0) parts.add(durationLabel(media.duration));
        return String.join(" · ", parts);
    }

    private static String durationLabel(double duration) {
        int seconds = (int) duration;
        return String.format(Locale.ROOT, "%d:%02d", seconds / 60, seconds % 60);
    }

    private static String formatFps(double fps) {
        return fps == (int) fps ? Integer.toString((int) fps) : String.format(Locale.ROOT, "%.2f", fps);
    }

    private String formatBytes(long bytes) {
        if (bytes <= 0) return "";
        Locale locale = language.getResources().getConfiguration().getLocales().get(0);
        String[] units = "ru".equals(locale.getLanguage())
                ? new String[]{"Б","КиБ","МиБ","ГиБ"} : new String[]{"B","KiB","MiB","GiB"};
        double number = bytes;
        int unit = 0;
        while (number >= 1024 && unit < units.length - 1) {
            number /= 1024;
            unit++;
        }
        return String.format(locale, unit == 0 ? "%.0f %s" : "%.1f %s", number, units[unit]);
    }

    private int saveText() {
        if (mode == MediaEngine.Mode.COVER) return R.string.save_cover;
        if (mode == MediaEngine.Mode.FRAME) return R.string.save_frame;
        if (mode == MediaEngine.Mode.CLIP_VIDEO || mode == MediaEngine.Mode.CLIP_AUDIO) return R.string.save_clip;
        if (media.local != null) return R.string.convert;
        return mode == MediaEngine.Mode.AUDIO ? R.string.download_audio : R.string.download_video;
    }

    private void modeButton(LinearLayout parent, int name, MediaEngine.Mode target, boolean enabled) {
        Button button = button(tr(name), mode == target, () -> {
            hideKeyboard();
            mode = target;
            render();
        });
        button.setEnabled(enabled && busy == null);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-2, dp(43));
        params.rightMargin = dp(5);
        parent.addView(button, params);
    }

    private void tab(LinearLayout tabs, int title, int destination) {
        Button button = button(tr(title), page == destination, () -> {
            hideKeyboard();
            page = destination;
            render();
        });
        weighted(tabs, button, destination == DOWNLOAD_PAGE ? 0 : 5);
    }

    private void spinner(LinearLayout body, int title, List<String> options, int selected, Consumer<Integer> pick) {
        add(body, label(tr(title), 12, muted, true), 2, 4);
        Spinner control = new Spinner(this);
        control.setContentDescription(tr(title));
        control.setPopupBackgroundDrawable(drawable(surface, 8, border));
        control.setPadding(dp(12), 0, dp(6), 0);
        control.setBackground(drawable(raised, 8, border));
        ArrayAdapter<String> adapter = new ArrayAdapter<String>(this,
                android.R.layout.simple_spinner_item, options) {
            @Override public View getView(int position, View recycled, android.view.ViewGroup parent) {
                TextView value = (TextView) super.getView(position, recycled, parent);
                value.setTextColor(text);
                value.setTextSize(14);
                return value;
            }

            @Override public View getDropDownView(int position, View recycled, android.view.ViewGroup parent) {
                TextView value = (TextView) super.getDropDownView(position, recycled, parent);
                value.setTextColor(text);
                value.setTextSize(14);
                value.setMinHeight(dp(42));
                return value;
            }
        };
        adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        control.setAdapter(adapter);
        control.setSelection(selected);
        control.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            @Override public void onItemSelected(AdapterView<?> parent, View view, int index, long id) {
                pick.accept(index);
            }
            @Override public void onNothingSelected(AdapterView<?> parent) {}
        });
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, dp(46));
        params.bottomMargin = dp(10);
        body.addView(control, params);
    }

    private void field(LinearLayout body, int title, EditText input, Consumer<String> change) {
        add(body, label(tr(title), 12, muted, true), 2, 4);
        input.setContentDescription(tr(title));
        watch(input, change);
        add(body, input, 0, 9);
    }

    private static void watch(EditText input, Consumer<String> change) {
        input.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence text, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence text, int start, int before, int count) {
                change.accept(text.toString());
            }
            @Override public void afterTextChanged(Editable editable) {}
        });
    }

    private EditText edit(String value, String hint, int type) {
        EditText input = new EditText(this);
        input.setSingleLine(true);
        input.setTextColor(text);
        input.setHintTextColor(muted);
        input.setTextSize(14);
        input.setInputType(type);
        input.setSelectAllOnFocus(false);
        input.setPadding(dp(12), dp(11), dp(12), dp(11));
        input.setMinHeight(dp(46));
        input.setBackground(drawable(raised, 8, border));
        input.setText(value);
        input.setHint(hint);
        return input;
    }

    private Button button(String title, boolean primary, Runnable action) {
        Button button = new Button(this);
        button.setAllCaps(false);
        button.setText(title);
        button.setTextSize(13);
        button.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        button.setTextColor(primary ? ink : text);
        button.setMinHeight(dp(43));
        button.setMinimumHeight(dp(43));
        button.setPadding(dp(12), 0, dp(12), 0);
        button.setBackground(new android.graphics.drawable.RippleDrawable(
                ColorStateList.valueOf(systemLight ? 0x22000000 : 0x32ffffff),
                drawable(primary ? accent : raised, 9, primary ? accent : border), null));
        button.setOnClickListener(view -> action.run());
        return button;
    }

    private void hideKeyboard() {
        View focus = getCurrentFocus();
        if (focus == null) return;
        InputMethodManager keyboard = (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE);
        keyboard.hideSoftInputFromWindow(focus.getWindowToken(), 0);
        focus.clearFocus();
    }

    private void chooseAppearance() {
        String theme = preferences.getString("theme", "dark");
        boolean systemIsLight = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                != Configuration.UI_MODE_NIGHT_YES;
        systemLight = "light".equals(theme) || "system".equals(theme) && systemIsLight;
        bg = Color.parseColor(systemLight ? "#F7F8F5" : "#151815");
        surface = Color.parseColor(systemLight ? "#F1F3EE" : "#1B1E1B");
        raised = Color.parseColor(systemLight ? "#FFFFFF" : "#252A25");
        border = Color.parseColor(systemLight ? "#CBD5C6" : "#3B4439");
        text = Color.parseColor(systemLight ? "#20291F" : "#EDF0EB");
        muted = Color.parseColor(systemLight ? "#536352" : "#A0AA9D");
        accent = Color.parseColor(systemLight ? "#3C642F" : "#C1EE83");
        ink = Color.parseColor(systemLight ? "#FFFFFF" : "#1B2714");
        Configuration translated = new Configuration(getResources().getConfiguration());
        translated.setLocale(new Locale(preferences.getString("language", "ru")));
        language = createConfigurationContext(translated);

        Window window = getWindow();
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false);
        } else {
            int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN;
            if (systemLight) flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            window.getDecorView().setSystemUiVisibility(flags);
        }
        window.setStatusBarColor(Color.TRANSPARENT);
        window.setNavigationBarColor(bg);
    }

    private String tr(int key) {
        return language.getString(key);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private static LinearLayout.LayoutParams wrap() {
        return new LinearLayout.LayoutParams(-1, -2);
    }

    private LinearLayout column() {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        return layout;
    }

    private LinearLayout row() {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.HORIZONTAL);
        return layout;
    }

    private LinearLayout card() {
        LinearLayout layout = column();
        layout.setPadding(dp(12), dp(10), dp(12), dp(12));
        layout.setBackground(drawable(surface, 10, border));
        return layout;
    }

    private GradientDrawable drawable(int fill, int radius, int stroke) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(fill);
        drawable.setCornerRadius(dp(radius));
        drawable.setStroke(dp(1), stroke);
        return drawable;
    }

    private TextView label(String value, int size, int color, boolean bold) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(size);
        view.setTextColor(color);
        if (bold) view.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        return view;
    }

    private void heading(LinearLayout parent, int title) {
        parent.addView(label(tr(title), 30, text, true), wrap());
    }

    private void line(LinearLayout parent) {
        View view = new View(this);
        view.setBackgroundColor(border);
        parent.addView(view, new LinearLayout.LayoutParams(-1, dp(1)));
    }

    private void add(LinearLayout parent, View child, int top, int bottom) {
        LinearLayout.LayoutParams params = wrap();
        params.topMargin = dp(top);
        params.bottomMargin = dp(bottom);
        parent.addView(child, params);
    }

    private void weighted(LinearLayout parent, View child, int left) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, -2, 1);
        params.leftMargin = dp(left);
        parent.addView(child, params);
    }
}
