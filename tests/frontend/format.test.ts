import assert from "node:assert/strict";
import test from "node:test";
import {
  aggregate,
  bytes,
  cleanName,
  defaultOptions,
  links,
  normalizeOptions,
  parseTime,
  platformHint,
  time,
} from "../../src/lib/format.ts";
import { initialSettings, type Task } from "../../src/types.ts";

test("restores optional editor values from persisted Rust options", () => {
  const saved = {
    video: { fps: null, maxSizeMib: null, interpolate: false },
    audio: { bitrate: 0 },
  };
  assert.deepEqual(normalizeOptions(saved), {
    video: { interpolate: false },
    audio: { bitrate: 0 },
  });
});

test("extracts unique supported links while preserving query time and playlist", () => {
  const url = "https://youtu.be/example?t=1m2s&list=example";
  assert.deepEqual(links(url + "\n" + url + " file:///tmp/test https://a:b@bad.example/"), [url]);
  assert.equal(platformHint(url), "YouTube");
  assert.equal(platformHint("https://notyoutube.com/test"), "notyoutube.com");
});

test("keeps millisecond precision and checks time boundaries", () => {
  assert.equal(parseTime("01:02:03.125"), 3723.125);
  assert.equal(parseTime("01:03,125"), 63.125);
  assert.equal(parseTime("90"), 90);
  assert.equal(parseTime("1:60"), undefined);
  assert.equal(parseTime("1:02:60"), undefined);
  assert.equal(parseTime("0.1234"), undefined);
  assert.equal(parseTime("-1"), undefined);
  assert.equal(time(59.9997, true), "00:01:00.000");
});

test("sanitizes filenames in the same way as the backend", () => {
  assert.equal(cleanName("Кириллица.MP4", "mp4"), "Кириллица");
  assert.equal(cleanName("COM¹.mp3", "mp3"), "_COM¹");
  assert.equal(cleanName("../../a"), ".._.._a");
  assert.equal(cleanName("🎵".repeat(200)).length, 168);
  assert.equal(bytes(0, "ru"), "0 Б");
});

test("does not guess aggregate progress for conversions or unknown downloads", () => {
  const task = (received: number, total?: number, stage: Task["stage"] = "downloading") =>
    ({
      stage,
      progress: { received, total, ratio: total == null ? null : received / total },
    }) as Task;
  assert.equal(aggregate([task(10, 20)]), 0.5);
  assert.equal(aggregate([task(10, 20), task(10, 80)]), 0.2);
  assert.equal(aggregate([task(10, 20), task(5)]), null);
  assert.equal(aggregate([task(10, 20, "converting"), task(10, 80)]), null);
});

test("uses the configured audio location for audio tasks", () => {
  const settings = { ...initialSettings, folder: "C:\\Download", audioFolder: "D:\\Music" };
  assert.equal(defaultOptions("audio", settings).folder, "D:\\Music");
  assert.equal(defaultOptions("clipAudio", settings).folder, "D:\\Music");
  assert.equal(defaultOptions("clipVideo", settings).folder, "C:\\Download");
});
