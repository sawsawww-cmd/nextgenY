package io.nextgeny.android;

import android.net.Uri;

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
import java.util.Locale;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

final class MusicTrack {
    record Details(String title, String artist) {}
    record Result(URI url, boolean spotify, Details details) {}

    private static final int HTML_LIMIT = 1024 * 1024;
    private static final int OEMBED_LIMIT = 64 * 1024;
    private static final Pattern SPOTIFY_TRACK =
            Pattern.compile("/(?:intl-[a-zA-Z-]{2,8}/)?track/([a-zA-Z0-9]{22})");
    private static final Pattern SPOTIFY_EMBED = Pattern.compile("/embed/track/([a-zA-Z0-9]{22})");
    private static final Pattern SPOTIFY_SHORT = Pattern.compile("/[a-zA-Z0-9]{1,128}");
    private static final Pattern YANDEX_TRACK = Pattern.compile("/track/[0-9]{1,20}");
    private static final Pattern YANDEX_ALBUM_TRACK =
            Pattern.compile("/(?:iframe/)?(album/[0-9]{1,20}/track/[0-9]{1,20})");
    private static final Pattern YANDEX_WIDGET = Pattern.compile("track/([0-9]{1,20})/([0-9]{1,20})");

    private MusicTrack() {}

    static URI canonical(URI submitted) throws MediaFailure {
        String host = submitted.getHost().toLowerCase(Locale.ROOT);
        if (!host.equals("open.spotify.com") && !host.equals("spotify.link") && !yandex(host)) return null;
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
        if (yandex(url.getHost())) {
            String html = read(url, "text/html", HTML_LIMIT, job);
            return new Result(url, false, html == null ? null : yandexDetails(html, url));
        }
        boolean shortLink = url.getHost().equals("spotify.link");
        URI endpoint = URI.create("https://open.spotify.com/oembed?url=" + Uri.encode(url.toString()));
        String body = read(endpoint, "application/json", OEMBED_LIMIT, job);
        JSONObject embed = spotifyEmbed(body);
        if (shortLink) {
            if (embed == null) throw new MediaFailure("trackLookup");
            url = spotifyEmbedTrack(embed.optString("html"));
            if (url == null) throw new MediaFailure("trackLink");
        }
        String title = embed == null ? null : displayText(embed.optString("title"));
        return new Result(url, true, title == null ? null : new Details(title, null));
    }

    private static JSONObject spotifyEmbed(String body) {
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

    static Details yandexDetails(String html, URI track) {
        var document = Jsoup.parse(html);
        Element ogUrl = document.selectFirst("meta[property=og:url][content]");
        Element ogTitle = document.selectFirst("meta[property=og:title][content]");
        if (ogUrl == null || ogTitle == null) return null;
        try {
            URI page = MediaRules.httpUri(ogUrl.attr("content"));
            URI target = canonical(page);
            if (target == null || !yandex(target.getHost()) || !lastPath(target).equals(lastPath(track))) {
                return null;
            }
        } catch (IllegalArgumentException | MediaFailure invalid) {
            return null;
        }
        String title = displayText(ogTitle.attr("content"));
        if (title == null) return null;
        Element ogDescription = document.selectFirst("meta[property=og:description][content]");
        String description = ogDescription == null ? "" : ogDescription.attr("content");
        int separator = description.indexOf(" • ");
        return new Details(title, separator < 0 ? null : displayText(description.substring(0, separator)));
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
