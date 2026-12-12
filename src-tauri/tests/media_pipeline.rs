use nextgeny_core::domain::{
    AudioOptions, Conflict, ImageOptions, Mode, Options, Settings, Source, SubtitleOptions, Tags,
    Thumbnail, Trim, VideoOptions,
};
use nextgeny_core::{downloader, multimedia, pipeline, processes, runtime::Runtime};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

struct Fixture {
    root: TempDir,
    runtime: Runtime,
    input: PathBuf,
    poster: PathBuf,
}

impl Fixture {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime");
        let runtime = Runtime::new(
            binary,
            root.path().join("cache"),
            root.path().join("components"),
        )
        .unwrap();
        assert!(
            runtime.available(),
            "run scripts/Prepare-Components.ps1 first"
        );
        let input = root.path().join("Синтетический тест.mp4");
        let poster = root.path().join("preview.jpg");
        let mut ffmpeg = runtime.process("ffmpeg").unwrap();
        ffmpeg
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-threads",
                "1",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:rate=24",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=880:sample_rate=44100",
                "-t",
                "4",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-movflags",
                "+faststart",
                "-metadata",
                "title=Fixture",
            ])
            .arg(&input);
        processes::capture(
            &mut ffmpeg,
            &CancellationToken::new(),
            Duration::from_secs(15),
            1024,
        )
        .await
        .unwrap();
        multimedia::write_image(
            &runtime,
            &input,
            &poster,
            multimedia::ImagePlan {
                time: Some(0.5),
                width: None,
                height: None,
                quality: Some(87),
            },
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        Self {
            root,
            runtime,
            input,
            poster,
        }
    }

    fn output(&self, mode: Mode, container: &str) -> Options {
        Options {
            mode,
            container: container.into(),
            name: "Готовый файл".into(),
            folder: self.root.path().to_owned(),
            conflict: Conflict::Number,
            video: VideoOptions::default(),
            audio: AudioOptions::default(),
            image: ImageOptions::default(),
            subtitle: SubtitleOptions::default(),
            trim: None,
        }
    }
}

#[tokio::test]
async fn local_transcode_exact_trim_audio_metadata_and_frame() {
    let fixture = Fixture::new().await;
    let cancel = CancellationToken::new();
    let settings = Settings::default();
    let media = multimedia::open_local(&fixture.runtime, &fixture.input, &cancel)
        .await
        .unwrap();
    assert_eq!(media.title, "Fixture");
    assert_eq!(media.duration, Some(4.0));
    assert!(media.has_audio() && media.has_video());

    let mut request = fixture.output(Mode::ClipVideo, "mp4");
    request.video = VideoOptions {
        fps: Some(30.0),
        height: Some(144),
        codec: Some("h264".into()),
        bitrate: Some(600),
        ..VideoOptions::default()
    };
    request.audio.codec = Some("aac".into());
    request.trim = Some(Trim {
        start: 0.625,
        end: 2.875,
        fast: false,
        partial: false,
    });
    let spec = pipeline::prepare(&fixture.runtime, &media, request, &cancel)
        .await
        .unwrap();
    let work = tempfile::tempdir_in(fixture.root.path()).unwrap();
    let inputs = pipeline::fetch(
        &fixture.runtime,
        &spec,
        work.path(),
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    let mut ratios = Vec::new();
    let result = pipeline::convert(
        &fixture.runtime,
        &spec,
        work.path(),
        &inputs,
        &settings,
        &cancel,
        |_, progress| {
            if let Some(ratio) = progress.ratio {
                ratios.push(ratio);
            }
        },
    )
    .await
    .unwrap();
    assert!(!ratios.is_empty());
    assert_eq!(result.height, Some(144));
    assert_eq!(result.fps, Some(30.0));
    assert_eq!(result.video_codec.as_deref(), Some("h264"));
    assert_eq!(result.audio_codec.as_deref(), Some("aac"));
    assert!((result.duration.unwrap() - 2.25).abs() < 0.12);
    let first = pipeline::publish(result.clone(), &spec, &cancel)
        .await
        .unwrap();
    let second = pipeline::publish(result, &spec, &cancel).await.unwrap();
    assert_eq!(first.path.file_name().unwrap(), "Готовый файл.mp4");
    assert_eq!(second.path.file_name().unwrap(), "Готовый файл (2).mp4");
    assert_ne!(first.path, fixture.input);

    let mut request = fixture.output(Mode::ClipAudio, "mp3");
    request.trim = Some(Trim {
        start: 0.75,
        end: 2.125,
        fast: false,
        partial: false,
    });
    request.audio = AudioOptions {
        bitrate: Some(128),
        channels: Some(1),
        sample_rate: Some(48000),
        tags: Tags {
            title: Some("Кириллица".into()),
            ..Tags::default()
        },
        ..AudioOptions::default()
    };
    let spec = pipeline::prepare(&fixture.runtime, &media, request, &cancel)
        .await
        .unwrap();
    let work = tempfile::tempdir_in(fixture.root.path()).unwrap();
    let inputs = pipeline::fetch(
        &fixture.runtime,
        &spec,
        work.path(),
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    let result = pipeline::convert(
        &fixture.runtime,
        &spec,
        work.path(),
        &inputs,
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    let probe = multimedia::inspect(&fixture.runtime, &result.path, &cancel)
        .await
        .unwrap();
    assert_eq!(probe.title.as_deref(), Some("Кириллица"));
    assert_eq!(result.audio_codec.as_deref(), Some("mp3"));
    assert_eq!(result.sample_rate, Some(48000));
    assert_eq!(result.channels, Some(1));
    assert!((result.duration.unwrap() - 1.375).abs() < 0.125);
    assert!(result.video_codec.is_none());

    let mut request = fixture.output(Mode::Frame, "png");
    request.image.time = Some(2.0);
    let spec = pipeline::prepare(&fixture.runtime, &media, request, &cancel)
        .await
        .unwrap();
    let work = tempfile::tempdir_in(fixture.root.path()).unwrap();
    let inputs = pipeline::fetch(
        &fixture.runtime,
        &spec,
        work.path(),
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    let result = pipeline::convert(
        &fixture.runtime,
        &spec,
        work.path(),
        &inputs,
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    assert_eq!(result.width, Some(320));
    assert_eq!(result.video_codec.as_deref(), Some("png"));

    let mut request = fixture.output(Mode::Video, "mp4");
    request.video.codec = Some("h264".into());
    request.video.max_size_mib = Some(0.5);
    let spec = pipeline::prepare(&fixture.runtime, &media, request, &cancel)
        .await
        .unwrap();
    let work = tempfile::tempdir_in(fixture.root.path()).unwrap();
    let inputs = pipeline::fetch(
        &fixture.runtime,
        &spec,
        work.path(),
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    let result = pipeline::convert(
        &fixture.runtime,
        &spec,
        work.path(),
        &inputs,
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    assert!(result.bytes <= 524_288);

    let mut decoder = fixture.runtime.process("ffmpeg").unwrap();
    decoder
        .args(["-v", "error", "-xerror", "-i"])
        .arg(&result.path)
        .args(["-f", "null", "-"]);
    processes::capture(&mut decoder, &cancel, Duration::from_secs(15), 1024)
        .await
        .unwrap();
}

#[tokio::test]
async fn downloads_direct_media_and_preserves_original_thumbnail() {
    let fixture = Fixture::new().await;
    let cancel = CancellationToken::new();
    let server = FixtureServer::start(&fixture);
    let settings = Settings::default();
    let mut media = downloader::analyze(
        &fixture.runtime,
        &server.url("video.mp4"),
        &settings,
        &cancel,
    )
    .await
    .unwrap();
    multimedia::enrich_remote(&fixture.runtime, &mut media, &cancel).await;
    assert!(matches!(media.source, Source::Remote { .. }));
    assert_eq!(media.duration, Some(4.0));
    assert!(media.has_audio() && media.has_video());

    let spec = pipeline::prepare(
        &fixture.runtime,
        &media,
        fixture.output(Mode::Video, "mkv"),
        &cancel,
    )
    .await
    .unwrap();
    let work = tempfile::tempdir_in(fixture.root.path()).unwrap();
    let mut bytes_read = 0;
    let inputs = pipeline::fetch(
        &fixture.runtime,
        &spec,
        work.path(),
        &settings,
        &cancel,
        |_, progress| {
            bytes_read = bytes_read.max(progress.received.unwrap_or(0));
        },
    )
    .await
    .unwrap();
    assert!(bytes_read > 0);
    let actual = multimedia::inspect(&fixture.runtime, &inputs.media, &cancel)
        .await
        .unwrap();
    assert_eq!(actual.output.width, Some(320));
    let result = pipeline::convert(
        &fixture.runtime,
        &spec,
        work.path(),
        &inputs,
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    assert_eq!(result.video_codec.as_deref(), Some("h264"));
    assert_eq!(result.audio_codec.as_deref(), Some("aac"));
    assert_eq!(result.extension, "mkv");

    let mut mux = spec.clone();
    mux.options.subtitle.application = Some("embed".into());
    let caption = work.path().join("captions.en.srt");
    std::fs::write(
        &caption,
        b"1\n00:00:00,300 --> 00:00:01,500\nSynthetic caption\n",
    )
    .unwrap();
    let with_caption = pipeline::Inputs {
        media: inputs.media,
        cover: None,
        captions: Some(caption),
        trim: None,
    };
    let output = pipeline::convert(
        &fixture.runtime,
        &mux,
        work.path(),
        &with_caption,
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    let streams = multimedia::inspect(&fixture.runtime, &output.path, &cancel)
        .await
        .unwrap()
        .streams;
    assert!(streams.iter().any(|stream| stream.codec == "subrip"));
    if fixture
        .runtime
        .capabilities(&cancel)
        .await
        .unwrap()
        .burn_subtitles
    {
        mux.options.subtitle.application = Some("burn".into());
        let result = pipeline::convert(
            &fixture.runtime,
            &mux,
            work.path(),
            &with_caption,
            &settings,
            &cancel,
            |_, _| {},
        )
        .await
        .unwrap();
        assert_eq!(result.video_codec.as_deref(), Some("h264"));
    }

    media.thumbnails.push(Thumbnail {
        url: server.url("preview.jpg"),
        width: Some(320),
        height: Some(180),
    });
    let work = tempfile::tempdir_in(fixture.root.path()).unwrap();
    let spec = pipeline::prepare(
        &fixture.runtime,
        &media,
        fixture.output(Mode::Thumbnail, "source"),
        &cancel,
    )
    .await
    .unwrap();
    let inputs = pipeline::fetch(
        &fixture.runtime,
        &spec,
        work.path(),
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    let output = pipeline::convert(
        &fixture.runtime,
        &spec,
        work.path(),
        &inputs,
        &settings,
        &cancel,
        |_, _| {},
    )
    .await
    .unwrap();
    assert_eq!(output.width, Some(320));
    assert_eq!(output.extension, "jpg");
    assert_eq!(
        std::fs::read(output.path).unwrap(),
        std::fs::read(&fixture.poster).unwrap()
    );
}

#[tokio::test]
async fn cancels_a_running_encoder() {
    let fixture = Fixture::new().await;
    let cancel = CancellationToken::new();
    let child_cancel = cancel.clone();
    let mut ffmpeg = fixture.runtime.process("ffmpeg").unwrap();
    ffmpeg.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-re",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x90:rate=30",
        "-t",
        "60",
        "-f",
        "null",
        "-",
    ]);
    let before = std::time::Instant::now();
    let run = tokio::spawn(async move {
        processes::capture(&mut ffmpeg, &child_cancel, Duration::from_secs(30), 1024).await
    });
    tokio::time::sleep(Duration::from_millis(225)).await;
    cancel.cancel();
    let result = run.await.unwrap().unwrap_err();
    assert_eq!(result.code, "cancelled");
    assert!(before.elapsed() < Duration::from_secs(5));
}

struct FixtureServer {
    address: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn start(fixture: &Fixture) -> Self {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let video = std::fs::read(&fixture.input).unwrap();
        let poster = std::fs::read(&fixture.poster).unwrap();
        let thread = std::thread::spawn(move || {
            for stream in server.incoming().flatten() {
                if running.load(Ordering::Acquire) {
                    break;
                }
                let _ = serve(stream, &video, &poster);
            }
        });
        Self {
            address,
            stop,
            thread: Some(thread),
        }
    }

    fn url(&self, file: &str) -> String {
        format!("http://{}/{file}", self.address)
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(mut stream: TcpStream, video: &[u8], poster: &[u8]) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") && request.len() < 8192 {
        let mut byte = [0];
        stream.read_exact(&mut byte)?;
        request.push(byte[0]);
    }
    let headers = String::from_utf8_lossy(&request);
    let first = headers.lines().next().unwrap_or("");
    let (body, mime) = if first.contains(" /video.mp4 ") {
        (video, "video/mp4")
    } else if first.contains(" /preview.jpg ") {
        (poster, "image/jpeg")
    } else {
        stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )?;
        return Ok(());
    };
    let range = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.eq_ignore_ascii_case("range") {
            return None;
        }
        let (first, last) = value.trim().strip_prefix("bytes=")?.split_once('-')?;
        Some((
            first.parse::<usize>().ok()?,
            last.parse::<usize>().ok().unwrap_or(body.len() - 1),
        ))
    });
    let (first_byte, last_byte) = range.unwrap_or((0, body.len() - 1));
    let last_byte = last_byte.min(body.len() - 1);
    if first_byte > last_byte {
        stream.write_all(
            b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )?;
        return Ok(());
    }
    let status = if range.is_some() {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
        last_byte - first_byte + 1
    )?;
    if range.is_some() {
        write!(
            stream,
            "Content-Range: bytes {first_byte}-{last_byte}/{}\r\n",
            body.len()
        )?;
    }
    stream.write_all(b"\r\n")?;
    if !first.starts_with("HEAD") {
        stream.write_all(&body[first_byte..=last_byte])?;
    }
    Ok(())
}
