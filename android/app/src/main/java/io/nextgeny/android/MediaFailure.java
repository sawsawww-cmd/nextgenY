package io.nextgeny.android;

import java.util.Locale;

final class MediaFailure extends Exception {
    final String code;

    MediaFailure(String code) {
        super(code);
        this.code = code;
    }

    static MediaFailure fromEngine(String output) {
        String text = output.toLowerCase(Locale.ROOT);
        if (text.contains("403") || text.contains("sign in") || text.contains("logged-in")
                || text.contains("login required") || text.contains("private video")
                || text.contains("drm")) return new MediaFailure("access");
        if (text.contains("unsupported url")) return new MediaFailure("unsupported");
        if (text.contains("404") || text.contains("removed") || text.contains("unavailable")) {
            return new MediaFailure("unavailable");
        }
        if (text.contains("no space left") || text.contains("not enough space")) {
            return new MediaFailure("space");
        }
        if (text.contains("timed out")) return new MediaFailure("timeout");
        if (text.contains("no address associated with hostname") || text.contains("name or service not known")
                || text.contains("temporary failure in name resolution") || text.contains("failed to resolve")
                || text.contains("connection refused") || text.contains("connection reset")
                || text.contains("network is unreachable") || text.contains("no route to host")) {
            return new MediaFailure("connection");
        }
        if (text.contains("no video formats") || text.contains("format is not available")) {
            return new MediaFailure("format");
        }
        if (text.contains("unknown encoder") || text.contains("invalid data found")) {
            return new MediaFailure("media");
        }
        return new MediaFailure("engine");
    }
}
