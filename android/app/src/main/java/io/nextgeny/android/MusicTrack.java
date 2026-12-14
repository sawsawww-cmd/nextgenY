package io.nextgeny.android;

import android.net.Uri;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.jsoup.Jsoup;
import org.jsoup.nodes.Element;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.text.Normalizer;
import java.time.Duration;
import java.time.format.DateTimeParseException;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

final class MusicTrack {
    enum Provider { SPOTIFY, YANDEX, LANE }

    record Details(String title, String artist, double duration) {}
    record Result(URI url, Provider provider, Details details) {}
    record Candidate(URI url, double duration) {}
    record Audio(URI url, AudioProvider provider, String title) {}
    record Search(AudioProvider provider, String query) {}
    record LaneTrack(Details details, String spotifyId) {}

    enum AudioProvider {
        SOUNDCLOUD("SoundCloud", "scsearch8:"), YOUTUBE("YouTube", "ytsearch8:");

        final String label;
        final String searchPrefix;

        AudioProvider(String label, String searchPrefix) {
            this.label = label;
            this.searchPrefix = searchPrefix;
        }

        URI url(JSONObject entry) {
            if (this == YOUTUBE) {
                String id = entry.optString("id");
                return id.matches("[a-zA-Z0-9_-]{11}")
                        ? URI.create("https://www.youtube.com/watch?v=" + id) : null;
            }
            try {
                URI url = MediaRules.httpUri(entry.optString("webpage_url"));
                if ("https".equalsIgnoreCase(url.getScheme()) && "soundcloud.com".equalsIgnoreCase(url.getHost())
                        && defaultPort(url) && SOUNDCLOUD_TRACK.matcher(url.getRawPath()).matches()) {
                    return URI.create("https://soundcloud.com" + url.getRawPath());
                }
            } catch (IllegalArgumentException invalid) {
                return null;
            }
            return null;
        }
    }

    private static final int HTML_LIMIT = 1024 * 1024;
    private static final int OEMBED_LIMIT = 64 * 1024;
    private static final Pattern SPOTIFY_TRACK =
            Pattern.compile("/(?:intl-[a-zA-Z-]{2,8}/)?track/([a-zA-Z0-9]{22})");
    private static final Pattern SPOTIFY_EMBED = Pattern.compile("/embed/track/([a-zA-Z0-9]{22})");
    private static final Pattern SPOTIFY_SHORT = Pattern.compile("/[a-zA-Z0-9]{1,128}");
    private static final Pattern SPOTIFY_ID = Pattern.compile("[a-zA-Z0-9]{22}");
    private static final Pattern YANDEX_TRACK = Pattern.compile("/track/[0-9]{1,20}");
    private static final Pattern YANDEX_ALBUM_TRACK =
            Pattern.compile("/(?:iframe/)?(album/[0-9]{1,20}/track/[0-9]{1,20})");
    private static final Pattern YANDEX_WIDGET = Pattern.compile("track/([0-9]{1,20})/([0-9]{1,20})");
    private static final Pattern LANE_SHARE = Pattern.compile("/share/[a-zA-Z0-9_-]{1,128}");
    private static final Pattern SOUNDCLOUD_TRACK = Pattern.compile("/[a-zA-Z0-9_-]{1,128}/[a-zA-Z0-9_-]{1,128}/*");
    private static final Pattern WORD_BREAK = Pattern.compile("[^\\p{L}\\p{N}]+");
    private static final String CYRILLIC = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
    private static final List<String> ROMAN = List.of(
            "a", "b", "v", "g", "d", "e", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p",
            "r", "s", "t", "u", "f", "h", "ts", "ch", "sh", "shch", "", "y", "", "e", "yu", "ya");
    private static final Set<String> TITLE_SUFFIXES = Set.of(" official audio", " audio", " official video",
            " official music video", " premera ofitsialnogo klipa", " ofitsialnyy klip",
            " official lyric video", " official visualizer", " official visualiser",
            " lyric video", " lyrics", " no copyright music");

    private MusicTrack() {}

    static URI canonical(URI submitted) throws MediaFailure {
        String host = submitted.getHost().toLowerCase(Locale.ROOT);
        if (!host.equals("open.spotify.com") && !host.equals("spotify.link") && !yandex(host)
                && !host.equals("share.sk-lane.com")) return null;
        String path = submitted.getRawPath();
        int end = path.length();
        while (end > 0 && path.charAt(end - 1) == '/') end--;
        path = path.substring(0, end);
        if (defaultPort(submitted)) {
            if (host.equals("open.spotify.com")) {
                Matcher track = SPOTIFY_TRACK.matcher(path);
                if (track.matches()) return URI.create("https://open.spotify.com/track/" + track.group(1));
            } else if (host.equals("spotify.link")) {
                if (SPOTIFY_SHORT.matcher(path).matches()) return URI.create("https://" + host + path);
            } else if (host.equals("share.sk-lane.com")) {
                if (LANE_SHARE.matcher(path).matches()) return URI.create("https://" + host + path);
            } else {
                if (YANDEX_TRACK.matcher(path).matches()) return URI.create("https://" + host + path);
                Matcher track = YANDEX_ALBUM_TRACK.matcher(path);
                if (track.matches()) return URI.create("https://" + host + "/" + track.group(1));
                String fragment = submitted.getRawFragment();
                if (path.equals("/iframe") && fragment != null) {
                    Matcher widget = YANDEX_WIDGET.matcher(fragment);
                    if (widget.matches()) {
                        return URI.create("https://" + host + "/album/" + widget.group(2) + "/track/" + widget.group(1));
                    }
                }
            }
        }
        throw new MediaFailure("trackLink");
    }

    static Result lookup(URI url, ProcessRunner.Job job) throws MediaFailure {
        String host = url.getHost();
        if (yandex(host)) {
            String html = read(url, "text/html", HTML_LIMIT, job);
            return new Result(url, Provider.YANDEX, html == null ? null : yandexDetails(html, url));
        }
        if (host.equals("share.sk-lane.com")) {
            String html = read(url, "text/html", HTML_LIMIT, job);
            LaneTrack lane = html == null ? null : laneDetails(html, url);
            Details details = lane == null ? null : lane.details();
            if (lane != null && lane.spotifyId() != null) {
                Details reference = spotifyPageDetails(lane.spotifyId(), job);
                if (sameTrackDetails(details, reference)) {
                    details = new Details(details.title(), details.artist(), reference.duration());
                }
            }
            return new Result(url, Provider.LANE, details);
        }
        JSONObject oembed = null;
        if (host.equals("spotify.link")) {
            oembed = spotifyOembed(url, job);
            if (oembed == null) throw new MediaFailure("trackLookup");
            url = spotifyEmbedTrack(oembed.optString("html"));
            if (url == null) throw new MediaFailure("trackLink");
        }
        Details details = spotifyPageDetails(lastPath(url), job);
        if (details == null) {
            if (oembed == null) oembed = spotifyOembed(url, job);
            String title = oembed == null ? null : displayText(oembed.optString("title"));
            if (title != null) details = new Details(title, null, 0);
        }
        return new Result(url, Provider.SPOTIFY, details);
    }

    private static Details spotifyPageDetails(String id, ProcessRunner.Job job) throws MediaFailure {
        URI page = URI.create("https://open.spotify.com/embed/track/" + id);
        String html = read(page, "text/html", HTML_LIMIT, job);
        return html == null ? null : spotifyDetails(html, id);
    }

    private static JSONObject spotifyOembed(URI url, ProcessRunner.Job job) throws MediaFailure {
        URI endpoint = URI.create("https://open.spotify.com/oembed?url=" + Uri.encode(url.toString()));
        String body = read(endpoint, "application/json", OEMBED_LIMIT, job);
        if (body == null) return null;
        try {
            JSONObject embed = new JSONObject(body);
            return "Spotify".equals(embed.optString("provider_name")) ? embed : null;
        } catch (JSONException error) {
            return null;
        }
    }

    static URI spotifyEmbedTrack(String html) {
        Element frame = Jsoup.parseBodyFragment(html).selectFirst("iframe[src]");
        if (frame == null) return null;
        try {
            URI url = MediaRules.httpUri(frame.attr("src"));
            Matcher path = SPOTIFY_EMBED.matcher(url.getRawPath());
            if ("https".equalsIgnoreCase(url.getScheme()) && "open.spotify.com".equalsIgnoreCase(url.getHost())
                    && defaultPort(url) && path.matches()) {
                return URI.create("https://open.spotify.com/track/" + path.group(1));
            }
        } catch (IllegalArgumentException invalid) {
            return null;
        }
        return null;
    }

    static Details spotifyDetails(String html, String id) {
        Element metadata = Jsoup.parse(html).selectFirst("script#__NEXT_DATA__[type=application/json]");
        if (metadata == null) return null;
        try {
            JSONObject entity = new JSONObject(metadata.data()).getJSONObject("props").getJSONObject("pageProps")
                    .getJSONObject("state").getJSONObject("data").getJSONObject("entity");
            if (!"track".equals(entity.optString("type")) || !id.equals(entity.optString("id"))) return null;
            String title = displayText(entity.optString("name"));
            JSONArray artists = entity.optJSONArray("artists");
            JSONObject first = artists == null ? null : artists.optJSONObject(0);
            return title == null ? null : new Details(title, name(first), seconds(entity.optDouble("duration")) / 1000);
        } catch (JSONException error) {
            return null;
        }
    }

    static Details yandexDetails(String html, URI track) {
        var document = Jsoup.parse(html);
        Element ogUrl = document.selectFirst("meta[property=og:url][content]");
        Element ogTitle = document.selectFirst("meta[property=og:title][content]");
        if (ogUrl == null || ogTitle == null) return null;
        if (!sameYandexTrack(ogUrl.attr("content"), track)) return null;
        String title = displayText(ogTitle.attr("content"));
        if (title == null) return null;
        Element ogDescription = document.selectFirst("meta[property=og:description][content]");
        String description = ogDescription == null ? "" : ogDescription.attr("content");
        int separator = description.indexOf(" • ");
        String artist = separator < 0 ? null : displayText(description.substring(0, separator));
        double duration = 0;
        var scripts = document.select("script[type=application/ld+json]");
        for (int i = 0; i < Math.min(16, scripts.size()); i++) {
            JSONObject recording = json(scripts.get(i).data());
            if (recording == null || !"MusicRecording".equals(recording.optString("@type"))
                    || !sameYandexTrack(recording.optString("url"), track)) continue;
            JSONObject byArtist = recording.optJSONObject("byArtist");
            if (byArtist == null && recording.optJSONArray("byArtist") != null) {
                byArtist = recording.optJSONArray("byArtist").optJSONObject(0);
            }
            String structuredArtist = name(byArtist);
            if (structuredArtist != null) artist = structuredArtist;
            duration = isoDuration(recording.optString("duration"));
            break;
        }
        return new Details(title, artist, duration);
    }

    private static boolean sameYandexTrack(String value, URI track) {
        try {
            URI target = canonical(MediaRules.httpUri(value));
            return target != null && yandex(target.getHost()) && lastPath(target).equals(lastPath(track));
        } catch (IllegalArgumentException | MediaFailure invalid) {
            return false;
        }
    }

    static LaneTrack laneDetails(String html, URI track) {
        var document = Jsoup.parse(html);
        Element ogUrl = document.selectFirst("meta[property=og:url][content]");
        Element ogTitle = document.selectFirst("meta[property=og:title][content]");
        Element ogDescription = document.selectFirst("meta[property=og:description][content]");
        if (ogUrl == null || ogTitle == null) return null;
        try {
            URI page = MediaRules.httpUri(ogUrl.attr("content"));
            if (!"https".equalsIgnoreCase(page.getScheme()) || !track.equals(canonical(page))) return null;
        } catch (IllegalArgumentException | MediaFailure invalid) {
            return null;
        }
        String title = displayText(ogTitle.attr("content"));
        String artist = ogDescription == null ? null : displayText(ogDescription.attr("content"));
        Element article = document.selectFirst("article[data-track-id]");
        String id = article == null ? "" : article.attr("data-track-id");
        return title == null ? null : new LaneTrack(new Details(title, artist, 0),
                SPOTIFY_ID.matcher(id).matches() ? id : null);
    }

    private static boolean sameTrackDetails(Details left, Details right) {
        return right != null && left.artist() != null && right.artist() != null
                && normalized(left.title()).equals(normalized(right.title()))
                && normalized(left.artist()).equals(normalized(right.artist()));
    }

    static String primaryArtist(Details details) {
        if (details.artist() == null) return "";
        return details.artist().split(", ", 2)[0];
    }

    static List<Search> searches(Details details) {
        String qualified = primaryArtist(details) + " " + details.title();
        List<Search> searches = new ArrayList<>();
        for (AudioProvider provider : AudioProvider.values()) {
            for (String term : List.of(qualified, details.title())) {
                searches.add(new Search(provider, provider.searchPrefix + term));
            }
        }
        return searches;
    }

    static List<Candidate> candidates(AudioProvider provider, Details details, JSONObject search) {
        List<Candidate> candidates = new ArrayList<>();
        JSONArray entries = search.optJSONArray("entries");
        if (entries == null) return candidates;
        for (int i = 0; i < Math.min(8, entries.length()); i++) {
            JSONObject entry = entries.optJSONObject(i);
            if (entry == null || !matches(details, entry)) continue;
            double duration = seconds(entry.optDouble("duration"));
            if (!closeDuration(details.duration(), duration)) continue;
            URI url = provider.url(entry);
            if (url != null) candidates.add(new Candidate(url, duration));
        }
        if (details.duration() > 0) {
            candidates.sort(Comparator.comparingDouble(candidate -> Math.abs(candidate.duration() - details.duration())));
        }
        return candidates;
    }

    static boolean matches(Details details, JSONObject entry) {
        String title = normalized(details.title());
        String artist = normalized(primaryArtist(details));
        String candidate = normalized(displayText(entry.optString("title")));
        if (title.isEmpty() || artist.isEmpty() || candidate.isEmpty()) return false;
        String alternateTitle = normalized(details.title(), 'j');
        return matches(title, artist, candidate, entry)
                || (!title.equals(alternateTitle) && matches(alternateTitle, artist, candidate, entry));
    }

    private static boolean matches(String title, String artist, String candidate, JSONObject entry) {
        if (sameTitle(candidate, artist + " " + title) || sameTitle(candidate, title + " " + artist)) return true;
        if (!sameTitle(candidate, title)) return false;
        for (String key : List.of("artist", "channel", "uploader")) {
            String name = normalized(displayText(entry.optString(key)));
            if (name.equals(artist) || name.equals(artist + " topic") || name.equals(artist + " official")) return true;
        }
        return false;
    }

    private static boolean sameTitle(String candidate, String base) {
        return candidate.startsWith(base) && (candidate.length() == base.length()
                || TITLE_SUFFIXES.contains(candidate.substring(base.length())));
    }

    static boolean searchable(Details details) {
        return details != null && !normalized(details.title()).isEmpty() && !normalized(primaryArtist(details)).isEmpty();
    }

    static boolean closeDuration(double expected, double actual) {
        return seconds(actual) > 0 && (expected <= 0 || Math.abs(actual - expected) <= Math.max(4, Math.min(12, expected * .04)));
    }

    private static String normalized(String text) {
        return normalized(text, 'y');
    }

    private static String normalized(String text, char shortI) {
        if (text == null) return "";
        String composed = Normalizer.normalize(text, Normalizer.Form.NFC);
        String words = WORD_BREAK.matcher(composed.toLowerCase(Locale.ROOT)).replaceAll(" ").trim();
        StringBuilder result = new StringBuilder(words.length());
        for (int i = 0; i < words.length(); i++) {
            char letter = words.charAt(i);
            int index = CYRILLIC.indexOf(letter);
            if (letter == 'й') result.append(shortI);
            else if (index >= 0) result.append(ROMAN.get(index));
            else result.append(letter);
        }
        return result.toString();
    }

    private static JSONObject json(String data) {
        try {
            return new JSONObject(data);
        } catch (JSONException error) {
            return null;
        }
    }

    private static String name(JSONObject object) {
        return object == null ? null : displayText(object.optString("name"));
    }

    private static double isoDuration(String value) {
        if (!value.startsWith("PT")) return 0;
        try {
            Duration duration = Duration.parse(value);
            return seconds(duration.getSeconds() + duration.getNano() / 1_000_000_000.0);
        } catch (DateTimeParseException invalid) {
            return 0;
        }
    }

    private static double seconds(double value) {
        return Double.isFinite(value) && value > 0 ? value : 0;
    }

    private static String lastPath(URI url) {
        String path = url.getRawPath();
        return path.substring(path.lastIndexOf('/') + 1);
    }

    private static boolean yandex(String host) {
        return switch (host) {
            case "music.yandex.ru", "music.yandex.by", "music.yandex.kz", "music.yandex.com" -> true;
            default -> false;
        };
    }

    private static boolean defaultPort(URI url) {
        return url.getPort() == -1 || url.getPort() == ("https".equalsIgnoreCase(url.getScheme()) ? 443 : 80);
    }

    private static String displayText(String value) {
        StringBuilder clean = new StringBuilder();
        value.trim().codePoints().filter(ch -> !Character.isISOControl(ch)).limit(300)
                .forEach(clean::appendCodePoint);
        return clean.length() == 0 ? null : clean.toString();
    }

    private static String read(URI url, String mediaType, int limit, ProcessRunner.Job job) throws MediaFailure {
        job.check();
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(12);
        HttpURLConnection request = null;
        try {
            request = (HttpURLConnection) url.toURL().openConnection();
            request.setInstanceFollowRedirects(false);
            request.setConnectTimeout(7000);
            request.setReadTimeout(5000);
            request.setRequestProperty("Accept", mediaType);
            request.setRequestProperty("User-Agent", "nextgenY");
            int status = request.getResponseCode();
            String type = request.getContentType();
            if (status != HttpURLConnection.HTTP_OK || type == null
                    || !type.split(";", 2)[0].trim().equalsIgnoreCase(mediaType)
                    || request.getContentLengthLong() > limit) {
                return null;
            }
            try (InputStream input = request.getInputStream()) {
                ByteArrayOutputStream data = new ByteArrayOutputStream();
                byte[] buffer = new byte[8192];
                int read;
                while ((read = input.read(buffer)) != -1) {
                    job.check();
                    if (data.size() + read > limit || System.nanoTime() - deadline >= 0) return null;
                    data.write(buffer, 0, read);
                }
                return data.toString(StandardCharsets.UTF_8.name());
            }
        } catch (IOException error) {
            job.check();
            return null;
        } finally {
            if (request != null) request.disconnect();
        }
    }
}
