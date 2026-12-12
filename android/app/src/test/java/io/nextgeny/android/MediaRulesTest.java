package io.nextgeny.android;

import org.junit.Test;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertThrows;
import static org.junit.Assert.assertTrue;

public final class MediaRulesTest {
    @Test public void permitsOnlyHttpSourcesWithoutCredentials() {
        assertEquals("/media.mp4", MediaRules.httpUri(" https://example.test/media.mp4 ").getPath());
        assertThrows(IllegalArgumentException.class, () -> MediaRules.httpUri("file:///tmp/example.mp4"));
        assertThrows(IllegalArgumentException.class, () -> MediaRules.httpUri("https://user@example.test/a"));
        assertThrows(IllegalArgumentException.class, () -> MediaRules.httpUri("https://example.test/a\n/b"));
    }

    @Test public void validatesSelectorsAndUnicodeNames() {
        assertTrue(MediaRules.formatId("hls-720p.1_a"));
        assertFalse(MediaRules.formatId("best+audio"));
        assertFalse(MediaRules.formatId("--output"));
        assertEquals("кадр_1", MediaRules.safeName("кадр/1.JPG", "jpg"));
        assertEquals("_NUL", MediaRules.safeName("NUL.mp4", "mp4"));
        assertEquals("media", MediaRules.safeName("...", "mp4"));
    }

    @Test public void parsesMillisecondTimecodesAndValidatesBounds() {
        assertEquals(3723.125, MediaRules.time("1:02:03,125"), 0.00001);
        assertEquals("01:02:03.125", MediaRules.timeText(3723.125));
        MediaRules.checkRange(0.020, 0.940, 1.0);
        assertThrows(IllegalArgumentException.class, () -> MediaRules.time("0:99"));
        assertThrows(IllegalArgumentException.class, () -> MediaRules.checkRange(0.020, 1.02, 1.0));
        assertThrows(IllegalArgumentException.class, () -> MediaRules.checkRange(0.940, 0.020, 1.0));
    }

    @Test public void distinguishesNetworkErrorsFromAccessRestrictions() {
        assertEquals("connection", MediaFailure.fromEngine("No address associated with hostname").code);
        assertEquals("access", MediaFailure.fromEngine("HTTP Error 403: Forbidden").code);
    }
}
