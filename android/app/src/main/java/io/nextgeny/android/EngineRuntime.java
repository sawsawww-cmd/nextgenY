package io.nextgeny.android;

import android.content.Context;
import android.system.Os;

import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.util.HashMap;
import java.util.Iterator;
import java.util.Map;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

final class EngineRuntime {
    private static final long MAX_EXTRACTED = 448L * 1024 * 1024;

    private final Context app;
    private final File nativeDir;
    private File root;

    EngineRuntime(Context context) {
        app = context.getApplicationContext();
        nativeDir = new File(app.getApplicationInfo().nativeLibraryDir);
    }

    synchronized void initialize() throws Exception {
        if (root != null) return;
        String abi = nativeDir.getName().contains("arm") ? "arm64-v8a" : "x86_64";
        File destination = new File(app.getNoBackupFilesDir(), "engines-0.18.1-2026.12.06-" + abi);
        if (new File(destination, "ready").isFile()) {
            root = destination;
            return;
        }
        JSONObject links;
        try (InputStream input = app.getAssets().open("links-" + abi + ".json")) {
            links = new JSONObject(new String(readLimited(input, 128 * 1024), StandardCharsets.UTF_8));
        }
        Path staging = Files.createTempDirectory(app.getNoBackupFilesDir().toPath(), "engine-");
        try {
            extract(new File(nativeDir, "libpython.zip.so"), staging.resolve("python"),
                    links.getJSONObject("python"));
            extract(new File(nativeDir, "libffmpeg.zip.so"), staging.resolve("ffmpeg"),
                    links.getJSONObject("ffmpeg"));
            Path extractor = staging.resolve("yt-dlp");
            try (InputStream asset = app.getAssets().open("yt-dlp")) {
                Files.copy(asset, extractor);
            }
            extractor.toFile().setReadOnly();
            Files.createFile(staging.resolve("ready"));
            Files.move(staging, destination.toPath(), StandardCopyOption.ATOMIC_MOVE);
            root = destination;
        } finally {
            deleteTree(staging);
        }
    }

    private static void extract(File archive, Path target, JSONObject links) throws Exception {
        Files.createDirectories(target);
        long remaining = MAX_EXTRACTED;
        byte[] buffer = new byte[16_384];
        try (ZipInputStream input = new ZipInputStream(new BufferedInputStream(new FileInputStream(archive)))) {
            ZipEntry entry;
            while ((entry = input.getNextEntry()) != null) {
                Path child = target.resolve(entry.getName()).normalize();
                if (!child.startsWith(target) || child.equals(target)) throw new IOException("Archive entry");
                if (entry.isDirectory()) {
                    Files.createDirectories(child);
                } else if (!links.has(entry.getName())) {
                    Files.createDirectories(child.getParent());
                    try (OutputStream output = Files.newOutputStream(child)) {
                        int read;
                        while ((read = input.read(buffer)) >= 0) {
                            remaining -= read;
                            if (remaining < 0) throw new IOException("Archive size");
                            output.write(buffer, 0, read);
                        }
                    }
                    if (entry.getName().contains("/lib/") && !child.toFile().setReadOnly()) {
                        throw new IOException("Engine file permissions");
                    }
                }
                input.closeEntry();
            }
        }
        Iterator<String> names = links.keys();
        while (names.hasNext()) {
            String key = names.next();
            String link = links.getString(key);
            Path file = target.resolve(key).normalize();
            if (!file.startsWith(target) || file.equals(target) || Paths.get(link).isAbsolute()
                    || !file.getParent().resolve(link).normalize().startsWith(target)) {
                throw new IOException("Archive link");
            }
            Files.createDirectories(file.getParent());
            Os.symlink(link, file.toString());
        }
    }

    static void deleteTree(Path path) {
        if (!Files.exists(path)) return;
        try (var stream = Files.walk(path)) {
            for (Path entry : stream.sorted(java.util.Comparator.reverseOrder())
                    .collect(java.util.stream.Collectors.toList())) {
                try {
                    Files.deleteIfExists(entry);
                } catch (IOException ignored) {
                    // Android cache can be reclaimed by the system.
                }
            }
        } catch (IOException ignored) {
            // Best-effort cleanup is limited to task and staging directories.
        }
    }

    static byte[] readLimited(InputStream input, int maximum) throws IOException {
        byte[] buffer = new byte[8192];
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        int read;
        while ((read = input.read(buffer)) >= 0) {
            if (read + bytes.size() > maximum) throw new IOException("Response size");
            bytes.write(buffer, 0, read);
        }
        return bytes.toByteArray();
    }

    File bin(String name) {
        return new File(nativeDir, name);
    }

    File extractor() {
        return new File(root, "yt-dlp");
    }

    Map<String, String> environment(boolean python, File work) {
        String py = new File(root, "python/usr").getAbsolutePath();
        String ff = new File(root, "ffmpeg/usr/lib").getAbsolutePath();
        Map<String, String> env = new HashMap<>();
        env.put("PATH", "/system/bin:" + nativeDir.getAbsolutePath());
        String libraries = python ? py + "/lib:" + ff : ff + ":" + py + "/lib";
        env.put("LD_LIBRARY_PATH", libraries + ":" + nativeDir.getAbsolutePath());
        env.put("SSL_CERT_FILE", py + "/etc/tls/cert.pem");
        env.put("PYTHONHOME", py);
        env.put("PYTHONIOENCODING", "utf-8");
        env.put("PYTHONUNBUFFERED", "1");
        env.put("PYTHONDONTWRITEBYTECODE", "1");
        env.put("HOME", work.getAbsolutePath());
        env.put("TMPDIR", work.getAbsolutePath());
        return env;
    }
}
