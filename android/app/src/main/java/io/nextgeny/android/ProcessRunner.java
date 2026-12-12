package io.nextgeny.android;

import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Consumer;

final class ProcessRunner {
    private static final int MAX_LINE = 65_536;
    private static final int MAX_CAPTURE = 8 * 1024 * 1024;
    private static final ScheduledExecutorService TIMERS =
            Executors.newSingleThreadScheduledExecutor(work -> {
                Thread thread = new Thread(work, "nextgeny process deadlines");
                thread.setDaemon(true);
                return thread;
            });

    static final class Job {
        private final AtomicBoolean cancelled = new AtomicBoolean();
        private volatile Process process;

        void cancel() {
            cancelled.set(true);
            Process child = process;
            if (child != null) child.destroy();
        }

        void check() throws MediaFailure {
            if (cancelled.get() || Thread.currentThread().isInterrupted()) {
                throw new MediaFailure("cancelled");
            }
        }

        void attach(Process child) {
            process = child;
            if (cancelled.get()) child.destroy();
        }

        void detach(Process child) {
            if (process == child) process = null;
        }
    }

    private final File supervisor;

    ProcessRunner(File supervisor) {
        this.supervisor = supervisor;
    }

    String run(File program, List<String> args, Map<String, String> env, File work, Job job,
            int timeout, Consumer<String> progress) throws IOException, MediaFailure {
        job.check();
        List<String> command = new ArrayList<>(args.size() + 2);
        command.add(supervisor.getAbsolutePath());
        command.add(program.getAbsolutePath());
        command.addAll(args);
        ProcessBuilder builder = new ProcessBuilder(command).directory(work).redirectErrorStream(true);
        builder.environment().putAll(env);
        Process process = builder.start();
        job.attach(process);
        AtomicBoolean expired = new AtomicBoolean();
        ScheduledFuture<?> deadline = TIMERS.schedule(() -> {
            expired.set(true);
            process.destroy();
        }, timeout, TimeUnit.SECONDS);
        try {
            process.getOutputStream().close();
            String result;
            try (BufferedInputStream data = new BufferedInputStream(process.getInputStream())) {
                result = progress == null ? capture(data) : readProgress(data, progress);
            }
            int status = process.waitFor();
            job.check();
            if (expired.get()) {
                throw new MediaFailure("timeout");
            }
            if (status != 0) {
                throw MediaFailure.fromEngine(result);
            }
            return result;
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            throw new MediaFailure("cancelled");
        } catch (IOException error) {
            job.check();
            if (expired.get()) {
                throw new MediaFailure("timeout");
            }
            throw error;
        } finally {
            deadline.cancel(false);
            if (process.isAlive()) process.destroy();
            job.detach(process);
        }
    }

    private static String capture(BufferedInputStream data) throws IOException, MediaFailure {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        byte[] buffer = new byte[8192];
        int read;
        while ((read = data.read(buffer)) >= 0) {
            if (bytes.size() + read > MAX_CAPTURE) {
                throw new MediaFailure("metadata");
            }
            bytes.write(buffer, 0, read);
        }
        return bytes.toString(StandardCharsets.UTF_8.name());
    }

    private static String readProgress(BufferedInputStream data, Consumer<String> listener)
            throws IOException {
        ByteArrayOutputStream line = new ByteArrayOutputStream();
        StringBuilder tail = new StringBuilder();
        int value;
        while ((value = data.read()) != -1) {
            if (value == '\n' || value == '\r') {
                if (line.size() > 0) {
                    String text = line.toString(StandardCharsets.UTF_8.name());
                    listener.accept(text);
                    tail.append(text).append('\n');
                    if (tail.length() > 16_384) tail.delete(0, tail.length() - 16_384);
                    line.reset();
                }
            } else if (line.size() < MAX_LINE) {
                line.write(value);
            }
        }
        return tail.toString();
    }
}
