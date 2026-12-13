package io.nextgeny.android;

import android.content.Context;

import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.HashMap;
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
        String version;
        try (InputStream input = app.getAssets().open("components.json")) {
            JSONObject components = new JSONObject(new String(readLimited(input, 128 * 1024), StandardCharsets.UTF_8));
            version = components.getString("runtimeVersion");
        }
        if (!version.matches("[a-zA-Z0-9.-]{1,100}")) throw new IOException("Engine version");
        File destination = new File(app.getNoBackupFilesDir(), "engines-" + version + "-" + abi);
        if (new File(destination, "ready").isFile()) {
            root = destination;
            return;
        }
        Path staging = Files.createTempDirectory(app.getNoBackupFilesDir().toPath(), "engine-");
        try {
            try (InputStream python = app.getAssets().open("python-" + abi + ".zip")) {
                extract(python, staging.resolve("python"));
            }
            for (String name : new String[] {"yt-dlp", "cacert.pem"}) {
                Path file = staging.resolve(name);
                try (InputStream asset = app.getAssets().open(name)) {
                    Files.copy(asset, file);
                }
                if (!file.toFile().setReadOnly()) throw new IOException("Engine file permissions");
            }
            Files.createFile(staging.resolve("ready"));
            Files.move(staging, destination.toPath(), StandardCopyOption.ATOMIC_MOVE);
            root = destination;
        } finally {
            deleteTree(staging);
        }
    }

    private static void extract(InputStream archive, Path target) throws IOException {
        Files.createDirectories(target);
        long remaining = MAX_EXTRACTED;
        byte[] buffer = new byte[16_384];
        try (ZipInputStream input = new ZipInputStream(new BufferedInputStream(archive))) {
            ZipEntry entry;
            while ((entry = input.getNextEntry()) != null) {
                Path child = target.resolve(entry.getName()).normalize();
                if (!child.startsWith(target) || child.equals(target)) throw new IOException("Archive entry");
                if (entry.isDirectory()) {
                    Files.createDirectories(child);
                } else {
                    Files.createDirectories(child.getParent());
                    try (OutputStream output = Files.newOutputStream(child)) {
                        int read;
                        while ((read = input.read(buffer)) >= 0) {
                            remaining -= read;
                            if (remaining < 0) throw new IOException("Archive size");
                            output.write(buffer, 0, read);
                        }
                    }
                    if (!child.toFile().setReadOnly()) {
                        throw new IOException("Engine file permissions");
                    }
                }
                input.closeEntry();
            }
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

    Map<String, String> environment(File work) {
        String py = new File(root, "python").getAbsolutePath();
        Map<String, String> env = new HashMap<>();
        env.put("PATH", "/system/bin:" + nativeDir.getAbsolutePath());
        env.put("LD_LIBRARY_PATH", nativeDir.getAbsolutePath());
        env.put("SSL_CERT_FILE", new File(root, "cacert.pem").getAbsolutePath());
        env.put("PYTHONHOME", py);
        env.put("PYTHONIOENCODING", "utf-8");
        env.put("PYTHONUNBUFFERED", "1");
        env.put("PYTHONDONTWRITEBYTECODE", "1");
        env.put("HOME", work.getAbsolutePath());
        env.put("TMPDIR", work.getAbsolutePath());
        return env;
    }
}
