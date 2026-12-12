package io.nextgeny.android;

import java.net.URI;
import java.util.Locale;
import java.util.regex.Pattern;

final class MediaRules {
    private static final Pattern FORMAT = Pattern.compile("[A-Za-z0-9][A-Za-z0-9_.-]{0,127}");
    private static final Pattern TIME = Pattern.compile("[0-9]+(?:[.,][0-9]{1,3})?");
    private static final Pattern DEVICES =
            Pattern.compile("(?i)^(CON|PRN|AUX|NUL|COM[1-9¹²³]|LPT[1-9¹²³]|CONIN\\$|CONOUT\\$) *(?:\\.|$)");

    private MediaRules() {}

    static URI httpUri(String raw) {
        String clean = raw.trim();
        if (clean.length() > 8192 || clean.codePoints().anyMatch(value ->
                Character.isISOControl(value) || Character.isWhitespace(value))) {
            throw new IllegalArgumentException("invalidUrl");
        }
        URI uri = URI.create(clean);
        String scheme = uri.getScheme();
        if (scheme == null || !("https".equalsIgnoreCase(scheme) || "http".equalsIgnoreCase(scheme))
                || uri.getHost() == null || uri.getRawUserInfo() != null) {
            throw new IllegalArgumentException("invalidUrl");
        }
        return uri;
    }

    static boolean formatId(String id) {
        return id != null && FORMAT.matcher(id).matches();
    }

    static double time(String input) {
        String[] parts = input.trim().split(":", -1);
        String last = parts[parts.length - 1];
        if (parts.length > 3 || !TIME.matcher(last).matches()) {
            throw new IllegalArgumentException("invalidTime");
        }
        double result = Double.parseDouble(last.replace(',', '.'));
        if (parts.length > 1 && result >= 60) {
            throw new IllegalArgumentException("invalidTime");
        }
        int multiplier = 60;
        for (int index = parts.length - 2; index >= 0; index--) {
            if (!parts[index].matches("[0-9]{1,7}")) {
                throw new IllegalArgumentException("invalidTime");
            }
            int value = Integer.parseInt(parts[index]);
            if (parts.length == 3 && index == 1 && value >= 60) {
                throw new IllegalArgumentException("invalidTime");
            }
            result += (long) value * multiplier;
            multiplier *= 60;
        }
        if (!Double.isFinite(result) || result > 360_000_000) {
            throw new IllegalArgumentException("invalidTime");
        }
        return result;
    }

    static String safeName(String input, String extension) {
        StringBuilder result = new StringBuilder();
        input.trim().codePoints().forEach(code -> {
            if (result.length() + Character.charCount(code) <= 154) {
                result.appendCodePoint(Character.isISOControl(code) || "<>:\"/\\|?*".indexOf(code) >= 0 ? '_' : code);
            }
        });
        String name = result.toString().replaceAll("[. ]+$", "");
        if (name.toLowerCase(Locale.ROOT).endsWith("." + extension)) {
            name = name.substring(0, name.length() - extension.length() - 1).replaceAll("[. ]+$", "");
        }
        if (DEVICES.matcher(name).find()) {
            name = "_" + name;
        }
        return name.isEmpty() ? "media" : name;
    }

    static void checkRange(double start, double end, double duration) {
        if (!Double.isFinite(start) || !Double.isFinite(end) || start < 0 || end - start < 0.001
                || (duration > 0 && end > duration + 0.001)) {
            throw new IllegalArgumentException("invalidTime");
        }
    }

    static String timeText(double seconds) {
        long milliseconds = Math.round(Math.max(seconds, 0) * 1000);
        long whole = milliseconds / 1000;
        return String.format(Locale.ROOT, "%02d:%02d:%02d.%03d",
                whole / 3600, whole / 60 % 60, whole % 60, milliseconds % 1000);
    }

    static String seconds(double value) {
        return String.format(Locale.ROOT, "%.3f", value);
    }
}
