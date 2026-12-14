/*
 * Desktop smoke test. Run with the application closed and a compiled Windows
 * package available: node scripts/Test-Desktop.mjs [path-to-nextgeny.exe]
 */
import assert from "node:assert/strict";
import { execFile, execFileSync, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { createServer } from "node:http";
import { readFile, mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { chromium } from "playwright-core";

const app = resolve(process.argv[2] ?? "src-tauri/target/release/nextgeny.exe");
const runtime = join(dirname(app), "runtime");
const temp = await mkdtemp(join(tmpdir(), "nextgeny-smoke-"));
const screenshots = resolve(process.env.NEXTGENY_SCREENSHOTS ?? "test-results/screenshots");
const captures = [];
const output = join(temp, "Сохранённые файлы");
await mkdir(output);
await mkdir(screenshots, { recursive: true });

const input = join(temp, "fixture.mp4");
const cover = join(temp, "cover.jpg");
const ffmpeg = join(runtime, "ffmpeg.exe");
const ffprobe = join(runtime, "ffprobe.exe");
const pwsh = join(process.env.SystemRoot, "System32/WindowsPowerShell/v1.0/powershell.exe");

execFileSync(ffmpeg, [
  "-hide_banner", "-loglevel", "error", "-y",
  "-f", "lavfi", "-i", "smptebars=size=640x360:rate=24",
  "-f", "lavfi", "-i", "sine=950:sample_rate=44100",
  "-t", "6", "-c:v", "libx264", "-c:a", "aac", "-movflags", "+faststart", input,
], { windowsHide: true });
execFileSync(ffmpeg, ["-hide_banner", "-loglevel", "error", "-y", "-ss", "2", "-i", input, "-frames:v", "1", "-update", "1", cover], { windowsHide: true });

const mp4 = await readFile(input);
const jpg = await readFile(cover);
const net = createServer((request, response) => {
  if (request.url === "/playlist.php" || request.url === "/redirect") {
    response.writeHead(302, { Location: "/fixture.mp4" }).end();
    return;
  }
  if (request.url === "/entry.html") {
    const base = "http://" + request.headers.host;
    response.writeHead(200, { "Content-Type": "text/html" });
    response.end('<html><head><title>Синтетическое медиа</title><meta property="og:image" content="' +
      base + '/cover.jpg"></head><body><video src="' + base + '/fixture.mp4" poster="' +
      base + '/cover.jpg" controls></video></body></html>');
    return;
  }
  if (request.url !== "/fixture.mp4" && request.url !== "/cover.jpg") {
    response.writeHead(404).end();
    return;
  }
  const media = request.url === "/fixture.mp4" ? mp4 : jpg;
  const type = request.url === "/fixture.mp4" ? "video/mp4" : "image/jpeg";
  const match = /^bytes=(\d+)-(\d*)$/.exec(request.headers.range ?? "");
  const start = match ? Number(match[1]) : 0;
  const end = match?.[2] ? Math.min(Number(match[2]), media.length - 1) : media.length - 1;
  if (start > end) {
    response.writeHead(416).end();
    return;
  }
  const headers = { "Content-Type": type, "Content-Length": end - start + 1, "Accept-Ranges": "bytes" };
  if (match) headers["Content-Range"] = "bytes " + start + "-" + end + "/" + media.length;
  response.writeHead(match ? 206 : 200, headers);
  if (request.method === "HEAD") {
    response.end();
  } else {
    let next = start;
    const timer = setInterval(() => {
      if (next > end) { clearInterval(timer); response.end(); return; }
      const until = Math.min(next + 1024, end + 1);
      response.write(media.subarray(next, until));
      next = until;
    }, 140);
    response.on("close", () => clearInterval(timer));
  }
});
net.listen(0, "127.0.0.1");
await once(net, "listening");
const http = "http://127.0.0.1:" + net.address().port;
const allocate = createServer();
allocate.listen(0, "127.0.0.1");
await once(allocate, "listening");
const cdp = allocate.address().port;
await new Promise((done) => allocate.close(done));
const profile = join(temp, "webview");
const launchedAt = Date.now();
function launch() {
  return spawn(app, [], {
    env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: profile, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=" + cdp },
    stdio: "ignore",
  });
}
let child = launch();
const browserAddress = "http://127.0.0.1:" + cdp;
let browser;
let page;
let baseline;
let clipboardBefore;
let originalTaskIds = new Set();
const result = { app, tests: [], metrics: {}, screenshots: captures };

function completed(name) {
  result.tests.push(name);
  process.stdout.write("PASS " + name + "\n");
}

function powershellLine(body) {
  return new Promise((done, fail) => {
    execFile(pwsh, ["-NoProfile", "-NonInteractive", "-Command", body], { windowsHide: true }, (error, stdout) => {
      if (error) fail(error);
      else done(stdout.trim());
    });
  });
}

async function stats(pid) {
  const raw = await powershellLine(
    "$tree=@(" + pid + "); $processes=Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name; " +
    "for($i=0;$i -lt 6;$i++){ $tree+=@($processes | Where-Object { $tree -contains $_.ParentProcessId -and $tree -notcontains $_.ProcessId } | ForEach-Object ProcessId) }; " +
    "$live=Get-Process -Id $tree -ErrorAction SilentlyContinue; " +
    "[pscustomobject]@{ total=($live | Measure-Object WorkingSet64 -Sum).Sum; privateBytes=($live | Measure-Object PrivateMemorySize64 -Sum).Sum; cpu=($live | Measure-Object CPU -Sum).Sum; " +
    "count=@($live).Count; engines=@($live | Where-Object { $_.Name -in @('ffmpeg','ffprobe','yt-dlp','deno') }).Count; " +
    "cores=[Environment]::ProcessorCount } | ConvertTo-Json -Compress",
  );
  return JSON.parse(raw);
}

async function acceptNativeFolderDialog(pid) {
  const command = `
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class NextgenFolderDialog {
  public delegate bool Visitor(IntPtr handle, IntPtr context);
  [DllImport("user32.dll")] private static extern bool EnumWindows(Visitor callback, IntPtr context);
  [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr handle);
  [DllImport("user32.dll")] private static extern bool IsWindowEnabled(IntPtr handle);
  [DllImport("user32.dll")] private static extern IntPtr GetDlgItem(IntPtr dialog, int item);
  [DllImport("user32.dll")] private static extern bool PostMessage(IntPtr handle, uint message, IntPtr wParam, IntPtr lParam);
  [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr handle, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr handle, StringBuilder name, int max);
  public static IntPtr[] List(int process) {
    var windows = new List<IntPtr>();
    EnumWindows(delegate(IntPtr handle, IntPtr context) {
      uint pid;
      GetWindowThreadProcessId(handle, out pid);
      if (pid != process || !IsWindowVisible(handle)) return true;
      var name = new StringBuilder(256);
      GetClassName(handle, name, name.Capacity);
      if (name.ToString() == "#32770") windows.Add(handle);
      return true;
    }, IntPtr.Zero);
    return windows.ToArray();
  }
  public static bool AcceptDefault(IntPtr dialog) {
    var button = GetDlgItem(dialog, 1);
    return button != IntPtr.Zero && IsWindowEnabled(button)
      && PostMessage(dialog, 0x0111, new IntPtr(1), button);
  }
}
'@
$buttonType=[System.Windows.Automation.PropertyCondition]::new(
  [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
  [System.Windows.Automation.ControlType]::Button
)
$buttons=@()
for($i=0;$i -lt 48;$i++) {
  foreach($handle in [NextgenFolderDialog]::List(${pid})) {
    if([NextgenFolderDialog]::AcceptDefault($handle)){
      'accepted'
      exit 0
    }
    $dialog=[System.Windows.Automation.AutomationElement]::FromHandle($handle)
    $items=$dialog.FindAll([System.Windows.Automation.TreeScope]::Descendants,$buttonType)
    foreach($button in $items) {
      if($button.Current.AutomationId -eq '1' -or $button.Current.Name -in @('Select Folder','Choose Folder','Open','Выбор папки','Выбрать папку','Открыть')) {
        $pattern=$button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
        $pattern.Invoke()
        'accepted'
        exit 0
      }
      $buttons+=($button.Current.AutomationId+'='+$button.Current.Name)
    }
  }
  Start-Sleep -Milliseconds 200
}
throw ('No folder confirmation control. Buttons: '+(($buttons | Select-Object -Unique -First 15) -join ', '))
`;
  assert.equal(await powershellLine(command), "accepted");
}

async function snap(name) {
  const file = join(screenshots, name + ".png");
  await page.screenshot({ path: file, animations: "disabled" });
  captures.push(file);
}

async function ipc(name, args = {}) {
  return page.evaluate(({ name, args }) => window.__TAURI_INTERNALS__.invoke(name, args), { name, args });
}

function findText(text) { return page.getByText(text, { exact: true }).first(); }

async function fillSource(url, timeout = 35000) {
  const input = page.getByRole("textbox", { name: "Ссылка на медиа" });
  await input.fill(url);
  await page.getByRole("button", { name: "Анализировать", exact: true }).click();
  await page.locator(".media-summary").waitFor({ timeout });
}

function probe(path) {
  return JSON.parse(execFileSync(ffprobe, ["-v", "error", "-show_streams", "-show_format", "-of", "json", "-i", path], { windowsHide: true, encoding: "utf8" }));
}

async function waitJob(name, stage, timeout = 50000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const { tasks } = await ipc("get_jobs");
    const job = tasks.find((item) => item.spec.options.name === name);
    if (job?.stage === stage) return job;
    if (job?.stage === "failed") throw new Error(JSON.stringify(job.error));
    await delay(220);
  }
  throw new Error(name + " did not reach " + stage);
}

async function attach() {
  let opened = false;
  for (let i = 0; i < 100 && !opened; i++) {
    try { opened = (await fetch(browserAddress + "/json/version")).ok; }
    catch { await delay(250); }
  }
  assert(opened, "WebView2 debugging port did not open");
  browser = await chromium.connectOverCDP(browserAddress, { timeout: 10000 });
  page = browser.contexts()[0].pages()[0];
  assert(page);
  await page.locator(".engine-status .ok").waitFor();
}

try {
  await attach();
  const faults = [];
  page.on("pageerror", (error) => faults.push(error.message));
  const startup = await page.evaluate(() => performance.timeOrigin + performance.getEntriesByName("nextgeny-ui-ready")[0].startTime);
  result.metrics.coldStartMs = Math.round(startup - launchedAt);
  const original = await ipc("bootstrap");
  baseline = original.settings;
  originalTaskIds = new Set(original.queue.tasks.map((task) => task.id));
  assert(await page.getByRole("heading", { name: "Скачать медиа" }).isVisible());
  const homeCredit = page.getByText("@adbChanell", { exact: true });
  assert(await homeCredit.isVisible());
  assert.equal(await homeCredit.evaluate((node) => getComputedStyle(node).fontSize), "11px");
  await snap("nextgenY-dark");
  completed("native first launch and home Telegram credit");

  const idleAt = Date.now();
  const idleStart = await stats(child.pid);
  await delay(2100);
  const idleEnd = await stats(child.pid);
  result.metrics.idleWorkingSetMiB = Number((idleEnd.total / 1048576).toFixed(1));
  result.metrics.idlePrivateCommitMiB = Number((idleEnd.privateBytes / 1048576).toFixed(1));
  result.metrics.idleMachineCpuPercent = Number((100 * Math.max(0, idleEnd.cpu - idleStart.cpu) /
    ((Date.now() - idleAt) / 1000 * idleEnd.cores)).toFixed(3));
  result.metrics.idleProcessCount = idleEnd.count;

  await page.getByRole("button", { name: "Тема", exact: true }).click();
  await page.locator('[data-theme="light"]').waitFor();
  await snap("nextgenY-light");
  completed("light theme");
  await page.getByRole("button", { name: "Тема", exact: true }).click();
  await page.locator('[data-theme="system"]').waitFor();
  await page.getByRole("button", { name: "Тема", exact: true }).click();
  await page.locator('[data-theme="dark"]').waitFor();

  await page.keyboard.press("Control+l");
  assert(await page.getByRole("textbox", { name: "Ссылка на медиа" }).evaluate((node) => node === document.activeElement));

  clipboardBefore = await ipc("read_clipboard");
  await ipc("write_clipboard", { value: http + "/fixture.mp4" });
  await page.getByRole("button", { name: "Вставить", exact: true }).click();
  let analysisSample;
  if (process.env.NEXTGENY_MEASURE_WORKLOAD) {
    await page.locator(".analysis-status").waitFor();
    analysisSample = stats(child.pid);
  }
  await page.locator(".media-summary").waitFor({ timeout: 35000 });
  if (analysisSample) result.metrics.analysis = await analysisSample;
  await findText("fixture").waitFor();
  await snap("nextgenY-source");
  completed("clipboard, network analysis and real media metadata");

  await page.getByLabel("Качество источника").selectOption({ index: 1 });
  await page.getByLabel("Формат файла").selectOption("mp4");
  await page.getByLabel("Видеокодек").selectOption("h264");
  await page.getByLabel("Частота кадров").selectOption("30");
  await page.locator("details.advanced summary").click();
  await page.getByLabel("Высота, px").fill("240");
  await page.getByLabel("Битрейт, Кбит/с", { exact: true }).fill("450");
  await page.getByLabel("Имя файла").fill("Кириллица — тест");
  await page.locator(".folder-field input").fill(output);
  if (process.env.NEXTGENY_TEST_NATIVE_DIALOG) {
    await page.locator(".folder-field").getByRole("button", { name: "Выбрать" }).click();
    await acceptNativeFolderDialog(child.pid);
    assert.equal(await realpath(await page.locator(".folder-field input").inputValue()), await realpath(output));
    completed("Windows folder picker");
  }
  await page.getByRole("button", { name: "Скачать видео", exact: true }).click();
  await page.getByRole("button", { name: "Загрузки", exact: true }).click();
  await page.locator(".drawer .task-row").filter({ hasText: "Кириллица — тест" }).waitFor({ timeout: 25000 });
  await page.locator(".orb.active .water").waitFor({ timeout: 15000 });
  result.metrics.download = await stats(child.pid);
  await snap("nextgenY-queue");
  const video = await waitJob("Кириллица — тест", "completed");
  const media = probe(video.output.path);
  const stream = media.streams.find((item) => item.codec_type === "video");
  assert.equal(stream.codec_name, "h264");
  assert.equal(stream.height, 240);
  assert.equal(stream.avg_frame_rate, "30/1");
  completed("video download, real liquid progress, Unicode output, FPS, resolution and codec");

  await page.keyboard.press("Escape");
  await page.locator(".mode-tabs").getByRole("button", { name: "Фрагмент", exact: true }).click();
  await page.getByLabel("Начало", { exact: true }).last().fill("00:00:01.250");
  await page.getByLabel("Конец", { exact: true }).last().fill("00:00:03.500");
  await page.keyboard.press("Tab");
  assert.equal(await page.locator(".timeline output").textContent(), "00:00:02.250");
  await page.getByLabel("Имя файла").fill("Фрагмент видео");
  await snap("nextgenY-clip");
  await page.getByRole("button", { name: "Сохранить фрагмент", exact: true }).click();
  const fragment = await waitJob("Фрагмент видео", "completed");
  assert(Math.abs(Number(probe(fragment.output.path).format.duration) - 2.25) < 0.17);
  completed("fragment editor, millisecond timecodes and media export");

  if (await page.locator(".drawer-dismiss").isVisible()) {
    await page.locator(".drawer").getByRole("button", { name: "Закрыть", exact: true }).click();
    await page.locator(".drawer-dismiss").waitFor({ state: "hidden" });
  }
  await page.locator(".mode-tabs").getByRole("button", { name: "Аудио", exact: true }).click();
  await page.getByLabel("Формат файла").selectOption("mp3");
  await page.getByLabel("Имя файла").fill("Тест аудио");
  await page.getByRole("button", { name: "Скачать аудио", exact: true }).click();
  const music = await waitJob("Тест аудио", "completed");
  assert.deepEqual(probe(music.output.path).streams.map((item) => item.codec_name), ["mp3"]);
  completed("audio download and MP3 extraction");

  await page.getByLabel("Имя файла").fill("Аудио для отмены");
  await page.getByRole("button", { name: "Скачать аудио", exact: true }).click();
  await page.getByRole("button", { name: "Загрузки", exact: true }).click();
  const cancelRow = page.locator(".drawer .task-row").filter({ hasText: "Аудио для отмены" });
  await cancelRow.getByRole("button", { name: "Отменить", exact: true }).click();
  await waitJob("Аудио для отмены", "cancelled");
  const idle = await stats(child.pid);
  assert.equal(idle.engines, 0);
  completed("cancellation and engine process cleanup");

  await page.keyboard.press("Escape");
  await page.locator(".mode-tabs").getByRole("button", { name: "Превью", exact: true }).click();
  await page.getByLabel("Таймкод кадра").fill("1.25");
  await page.getByLabel("Имя файла").fill("Тест кадра");
  await page.getByRole("button", { name: "Извлечь кадр", exact: true }).click();
  const frame = await waitJob("Тест кадра", "completed");
  assert.equal(probe(frame.output.path).streams[0].codec_name, "mjpeg");
  completed("frame export when the source has no artwork");

  await fillSource(http + "/entry.html");
  await page.locator(".media-poster img").waitFor({ timeout: 15000 });
  await page.locator(".mode-tabs").getByRole("button", { name: "Превью", exact: true }).click();
  await page.getByLabel("Имя файла").fill("Тест обложки");
  await page.locator(".folder-field input").fill(output);
  await snap("nextgenY-thumbnail");
  await page.getByRole("button", { name: "Сохранить превью", exact: true }).click();
  const thumbnail = await waitJob("Тест обложки", "completed");
  assert.deepEqual(await readFile(thumbnail.output.path), jpg);
  completed("embedded thumbnail rendering and original image download");

  await page.keyboard.press("Control+h");
  await page.getByRole("heading", { name: "История" }).waitFor();
  await page.getByRole("searchbox", { name: "Поиск по истории" }).fill("Кириллица");
  assert.equal(await page.locator(".history-list .task-row").count(), 1);
  completed("history search");

  await page.getByRole("button", { name: "Настройки", exact: true }).click();
  await page.getByRole("button", { name: "Компоненты", exact: true }).click();
  await findText("ffprobe").waitFor();
  const settingsCredit = page.getByText("@adbChanell", { exact: true });
  await settingsCredit.scrollIntoViewIfNeeded();
  assert(await settingsCredit.isVisible());
  assert(await settingsCredit.evaluate((node) => node.closest(".project-credit").nextElementSibling === null));
  await snap("nextgenY-settings");
  completed("actual component versions and Telegram credit at the bottom of settings");
  if (process.env.NEXTGENY_TEST_HARDWARE) {
    const capabilities = await ipc("media_capabilities", { testHardware: true });
    assert(capabilities.hardware.every((name) => capabilities.encoders.includes(name)));
    result.hardwareEncoders = capabilities.hardware;
    completed("hardware encoder detection by launching the encoders");
  }

  await page.getByRole("button", { name: "Скачать", exact: true }).click();
  const clear = page.getByRole("button", { name: "Очистить", exact: true });
  if (await clear.isVisible()) await clear.click();
  const source = page.getByRole("textbox", { name: "Ссылка на медиа" });
  await source.fill(http + "/gone.mp4");
  await page.getByRole("button", { name: "Анализировать", exact: true }).click();
  await page.locator(".inline-alert").waitFor({ timeout: 25000 });
  completed("real network error shown in native window");

  const cdpSession = await page.context().newCDPSession(page);
  await cdpSession.send("Emulation.setDeviceMetricsOverride", { width: 620, height: 460, deviceScaleFactor: 1, mobile: false });
  assert(await page.getByRole("button", { name: "Скачать", exact: true }).isVisible());
  assert(await page.locator(".source-controls").evaluate((node) => node.getBoundingClientRect().right < innerWidth));
  await snap("nextgenY-compact");
  await cdpSession.send("Emulation.clearDeviceMetricsOverride");
  await cdpSession.detach();
  completed("compact viewport and keyboard navigation");
  if (process.env.NEXTGENY_TEST_MUSIC === "1") {
    const tracks = [
      ["https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl", "Cut To The Feeling"],
      ["https://spotify.link/8rkAay7FCXb", "Flesh"],
    ];
    for (const [url, title] of tracks) {
      await fillSource(url, 90000);
      const track = page.locator(".track-summary");
      await track.getByRole("heading", { name: title, exact: true }).waitFor();
      assert(await track.getByRole("button", { name: "Открыть в сервисе" }).isEnabled());
    }
    const previewLinks = [
      ["https://music.yandex.ru/album/419460/track/71263", "Яндекс Музыка", "Gimme Shelter", "The Rolling Stones"],
    ];
    if (process.env.NEXTGENY_TEST_LANE_URL) {
      previewLinks.push([process.env.NEXTGENY_TEST_LANE_URL, "Lane"]);
    }
    for (const [url, provider, title, artist] of previewLinks) {
      await fillSource(url);
      const card = page.locator(".track-summary");
      await card.getByText(provider, { exact: true }).waitFor();
      assert(await card.getByRole("heading", { name: title, exact: !!title }).textContent());
      if (artist) await card.getByText(artist, { exact: true }).waitFor();
      assert(await card.getByRole("button", { name: "Открыть в сервисе" }).isEnabled());
      assert.equal(await card.getByRole("button").count(), 1);
      assert.equal(await page.locator(".mode-tabs").count(), 0);
      const preview = await ipc("analyze_source", { requestId: randomUUID(), source: { kind: "remote", url } });
      assert(preview.trackPreviewOnly);
      assert(preview.author);
      assert.equal(preview.trackAudio, undefined);
      assert.deepEqual(preview.formats, []);
      assert.deepEqual(await ipc("track_versions", { requestId: randomUUID(), mediaKey: preview.key }), []);
      const error = await page.evaluate(async ({ mediaKey, options }) => {
        try {
          await window.__TAURI_INTERNALS__.invoke("create_jobs", { drafts: [{ mediaKey, options }] });
        } catch (failure) {
          return failure.code;
        }
      }, { mediaKey: preview.key, options: { ...music.spec.options, conflict: "number" } });
      assert.equal(error, "trackAudioUnavailable");
    }
    completed("preview-only catalog tracks cannot be queued or matched");

    await fillSource("https://share.sk-lane.com/share/InvalidReleaseLinkExample", 35000);
    await page.locator(".track-summary").getByText(/Сервис не предоставил сведения о треке/).waitFor();
    assert.equal(await page.locator(".mode-tabs").count(), 0);
    completed("Spotify and Yandex Music metadata and unavailable Lane share");

    // Monkeys Spinning Monkeys by Kevin MacLeod is licensed under CC BY 4.0.
    await fillSource("https://open.spotify.com/track/1VsTvfmPwrJxIP5idldxX7", 90000);
    const track = page.locator(".track-summary");
    await track.getByRole("heading", { name: "Monkeys Spinning Monkeys" }).waitFor();
    await track.getByRole("button", { name: "Открыть источник аудио" }).waitFor();
    await page.getByLabel("Формат файла").selectOption("mp3");
    await page.getByLabel("Имя файла").fill("Catalog track CC BY");
    await page.locator(".folder-field input").fill(output);
    await page.getByRole("button", { name: "Скачать аудио", exact: true }).click();
    const saved = await waitJob("Catalog track CC BY", "completed", 120000);
    const audio = probe(saved.output.path);
    assert.deepEqual(audio.streams.map((stream) => stream.codec_name), ["mp3"]);
    assert(Number(audio.format.duration) > 120 && Number(audio.format.duration) < 132);
    assert.match(saved.spec.source.url, /^https:\/\/(soundcloud\.com|www\.youtube\.com)\//);
    completed("catalog audio downloaded and verified as full-length MP3");

    const otherVersions = track.getByRole("button", { name: "Другие версии" });
    await otherVersions.click();
    const choices = track.locator("#track-versions li");
    await choices.first().waitFor({ timeout: 65000 });
    assert((await choices.count()) <= 3);
    assert(await choices.first().getByRole("button", { name: "Открыть", exact: true }).isEnabled());
    const choose = choices.first().getByRole("button", { name: "Выбрать", exact: true });
    await choose.click();
    assert.equal(await choose.getAttribute("aria-pressed"), "true");
    await snap("nextgenY-music-download");
    await page.locator(".mode-tabs").getByRole("button", { name: "Фрагмент", exact: true }).click();
    await page.getByLabel("Начало", { exact: true }).last().fill("00:00:01.000");
    await page.getByLabel("Конец", { exact: true }).last().fill("00:00:04.000");
    await page.getByLabel("Имя файла").fill("Alternate catalog recording CC BY");
    await page.getByRole("button", { name: "Сохранить фрагмент", exact: true }).click();
    const alternative = await waitJob("Alternate catalog recording CC BY", "completed", 120000);
    assert.match(alternative.spec.source.url, /^https:\/\/(soundcloud\.com|www\.youtube\.com)\//);
    assert.notEqual(alternative.spec.source.url, saved.spec.source.url);
    assert(Math.abs(Number(probe(alternative.output.path).format.duration) - 3) < 0.12);
    await track.getByRole("button", { name: "Вернуть автовыбор" }).click();
    assert.equal(await choose.getAttribute("aria-pressed"), "false");
    completed("catalog recording choice, alternate clip and restoration of the automatic source");
  }
  if (process.env.NEXTGENY_PUBLIC_URL) {
    await fillSource(process.env.NEXTGENY_PUBLIC_URL);
    await page.locator(".mode-tabs").getByRole("button", { name: "Видео", exact: true }).click();
    await page.getByLabel("Формат файла").selectOption("mkv");
    await page.getByLabel("Видеокодек").selectOption({ index: 0 });
    await page.getByLabel("Имя файла").fill("Public direct sample");
    await page.locator(".folder-field input").fill(output);
    await page.getByRole("button", { name: "Скачать видео", exact: true }).click();
    const sample = await waitJob("Public direct sample", "completed");
    assert(probe(sample.output.path).streams.some((item) => item.codec_type === "video"));
    completed("licensed public direct media download");
  }
  if (process.env.NEXTGENY_MEASURE_WORKLOAD) {
    const source = await ipc("analyze_source", {
      requestId: "benchmark-remote", source: { kind: "remote", url: http + "/fixture.mp4" },
    });
    const template = { ...video.spec.options, folder: output, conflict: "number" };
    const names = ["Параллельный A", "Параллельный B"];
    await ipc("create_jobs", {
      drafts: names.map((name) => ({ mediaKey: source.key, options: { ...template, name } })),
    });
    await Promise.all(names.map((name) => waitJob(name, "downloading")));
    result.metrics.parallelDownloads = await stats(child.pid);
    await Promise.all(names.map((name) => waitJob(name, "completed")));

    const local = await ipc("analyze_source", {
      requestId: "benchmark-local", source: { kind: "local", path: input },
    });
    const capabilities = await ipc("media_capabilities", { testHardware: false });
    const name = "Замер конвертации";
    await ipc("create_jobs", { drafts: [{
      mediaKey: local.key,
      options: {
        ...template, name,
        video: { codec: "h264", height: 480, fps: 45, interpolate: capabilities.frameInterpolation, bitrate: 1200 },
      },
    }] });
    await waitJob(name, "converting");
    result.metrics.conversion = await stats(child.pid);
    await waitJob(name, "completed", 120000);
    completed("parallel downloads and local conversion workload");
  }
  if (process.env.NEXTGENY_TEST_RECOVERY) {
    await fillSource(http + "/fixture.mp4");
    await page.locator(".mode-tabs").getByRole("button", { name: "Видео", exact: true }).click();
    await page.getByLabel("Формат файла").selectOption("mkv");
    await page.getByLabel("Имя файла").fill("Восстановленная очередь");
    await page.locator(".folder-field input").fill(output);
    await ipc("set_queue_paused", { paused: true });
    await page.getByRole("button", { name: "Скачать видео", exact: true }).click();
    const queued = await waitJob("Восстановленная очередь", "queued");
    const saved = await ipc("bootstrap");
    await ipc("save_settings", { settings: { ...saved.settings, history: false } });
    await browser.close();
    browser = undefined;
    page = undefined;
    if (child.exitCode === null && child.signalCode === null) {
      const gone = once(child, "exit");
      child.kill();
      await gone;
    }
    for (let attempt = 0; attempt < 30; attempt++) {
      try { await fetch(browserAddress + "/json/version"); }
      catch { break; }
      await delay(100);
    }
    child = launch();
    await attach();
    const reopened = await ipc("bootstrap");
    assert.equal(reopened.settings.history, false);
    assert(reopened.queue.tasks.some((item) => item.id === video.id && item.stage === "completed"));
    completed("disabling history preserves previously saved entries");
    const recovered = await waitJob("Восстановленная очередь", "interrupted");
    assert.equal(recovered.id, queued.id);
    await ipc("queue_action", { id: recovered.id, action: "retry" });
    const resumed = await waitJob("Восстановленная очередь", "completed");
    assert.equal(resumed.id, queued.id);
    completed("persisted queue recovery after a stopped application");
  }
  assert.deepEqual(faults, []);
} finally {
  if (page) {
    try {
      if (clipboardBefore !== undefined && await ipc("read_clipboard") === http + "/fixture.mp4") {
        await ipc("write_clipboard", { value: clipboardBefore });
      }
      if (baseline) await ipc("save_settings", { settings: baseline });
      const { tasks } = await ipc("get_jobs");
      for (const task of tasks.filter((task) => !originalTaskIds.has(task.id))) {
        if (!["completed", "failed", "cancelled", "interrupted", "paused"].includes(task.stage)) {
          await ipc("queue_action", { id: task.id, action: "cancel" });
          await delay(250);
        }
        await ipc("queue_action", { id: task.id, action: "remove" });
      }
    } catch { /* A failing smoke test may have closed the app. */ }
  }
  await writeFile(resolve("test-results/desktop.json"), JSON.stringify(result, null, 2));
  if (browser) await browser.close().catch(() => {});
  if (child.exitCode === null) {
    await powershellLine("$p=Get-Process -Id " + child.pid + " -ErrorAction SilentlyContinue; if($p){ [void]$p.CloseMainWindow() }").catch(() => {});
    await Promise.race([once(child, "exit").catch(() => {}), delay(2000)]);
    if (child.exitCode === null) child.kill();
  }
  net.closeAllConnections();
  net.close();
  await rm(temp, { recursive: true, force: true, maxRetries: 3 }).catch(() => {});
}
