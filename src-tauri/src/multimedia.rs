use crate::domain::{
    AppError, Capabilities, MediaFormat, MediaInfo, Mode, Options, Output, Progress, Result,
    Settings, Source, Stage, TaskSpec, Trim,
};
use crate::processes;
use crate::runtime::Runtime;
use crate::validate::{display_path, local_media};
use base64::Engine;
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

const MEDIA_DEMUXERS: &str = "mov,matroska,webm,avi,mpegts,mpeg,mpegvideo,flv,asf,mp3,aac,flac,wav,ogg,aiff,ac3,eac3,ape,wv,mjpeg,image2,image2pipe,png_pipe,jpeg_pipe,gif,webp_pipe,av1,hevc,h264";

#[derive(Clone, Debug)]
pub struct Inspection {
    pub output: Output,
    pub streams: Vec<Stream>,
    pub title: Option<String>,
    pub artist: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Stream {
    pub index: u32,
    pub kind: String,
    pub codec: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub bitrate: Option<u64>,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
    pub attached: bool,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub pixel_format: Option<String>,
    pub language: Option<String>,
}

impl Inspection {
    pub fn video(&self) -> Option<&Stream> {
        self.streams
            .iter()
            .find(|item| item.kind == "video" && !item.attached)
    }
    pub fn audio(&self) -> Option<&Stream> {
        self.streams.iter().find(|item| item.kind == "audio")
    }

    pub fn formats(&self) -> Vec<MediaFormat> {
        let ext = self.output.extension.clone();
        let mut formats: Vec<_> = self
            .streams
            .iter()
            .filter(|item| item.kind == "video" && !item.attached || item.kind == "audio")
            .map(|item| {
                let is_video = item.kind == "video";
                MediaFormat {
                    id: format!("stream-{}", item.index),
                    ext: ext.clone(),
                    width: item.width,
                    height: item.height,
                    fps: item.fps,
                    video_codec: is_video.then(|| item.codec.clone()),
                    audio_codec: (!is_video).then(|| item.codec.clone()),
                    bitrate: item.bitrate.map(|rate| rate as f64 / 1000.0),
                    audio_bitrate: if is_video {
                        None
                    } else {
                        item.bitrate.map(|rate| rate as f64 / 1000.0)
                    },
                    bytes: None,
                    estimated: false,
                    language: item.language.clone(),
                    dynamic_range: if is_video {
                        item.color_transfer.as_deref().map(|color| {
                            match color {
                                "smpte2084" => "HDR10",
                                "arib-std-b67" => "HLG",
                                _ => "SDR",
                            }
                            .into()
                        })
                    } else {
                        None
                    },
                    sample_rate: item.sample_rate,
                    channels: item.channels,
                }
            })
            .collect();
        if formats.len() == 1
            && let Some(format) = formats.first_mut()
        {
            format.bytes = (self.output.bytes > 0).then_some(self.output.bytes);
        }
        formats
    }
}

fn numeric(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|number| number.is_finite() && *number > 0.0)
}
fn dimension(value: &Value) -> Option<u32> {
    numeric(value)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
}
fn fraction(value: &Value) -> Option<f64> {
    let (numerator, denominator) = value.as_str()?.split_once('/')?;
    let value = numerator.parse::<f64>().ok()? / denominator.parse::<f64>().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

async fn probe_args(
    runtime: &Runtime,
    input: &std::ffi::OsStr,
    cancel: &CancellationToken,
    network: bool,
) -> Result<Value> {
    let mut cmd = runtime.process("ffprobe")?;
    cmd.args([
        "-v",
        "error",
        "-protocol_whitelist",
        if network {
            "http,https,tcp,tls"
        } else {
            "file,pipe"
        },
        "-format_whitelist",
        MEDIA_DEMUXERS,
        "-analyzeduration",
        "5000000",
        "-probesize",
        "5000000",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        "-i",
    ])
    .arg(input);
    let bytes = processes::capture(
        &mut cmd,
        cancel,
        Duration::from_secs(if network { 12 } else { 25 }),
        2 * 1024 * 1024,
    )
    .await?;
    serde_json::from_slice(&bytes).map_err(|_| AppError::new("invalidMedia"))
}

pub async fn inspect(
    runtime: &Runtime,
    path: &Path,
    cancel: &CancellationToken,
) -> Result<Inspection> {
    let path = display_path(path);
    let data = probe_args(runtime, path.as_os_str(), cancel, false).await?;
    let size = std::fs::metadata(&path)
        .map_err(|_| AppError::new("invalidMedia"))?
        .len();
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_string();
    parse_probe(&data, path, ext, size)
}

pub async fn enrich_remote(runtime: &Runtime, media: &mut MediaInfo, cancel: &CancellationToken) {
    let Source::Remote { url } = &media.source else {
        return;
    };
    if media.platform != "HTTP"
        || media.live
        || media.formats.len() != 1
        || !media.formats.iter().any(|entry| {
            entry.audio_codec.as_deref() == Some("unknown")
                || entry.video_codec.as_deref() == Some("unknown")
        })
    {
        return;
    }
    let Some(first) = media.formats.first_mut() else {
        return;
    };
    let path = PathBuf::from(&first.ext);
    let Ok(data) = probe_args(runtime, std::ffi::OsStr::new(url), cancel, true).await else {
        return;
    };
    if let Ok(inspection) = parse_probe(&data, path, first.ext.clone(), 0) {
        media.duration = inspection.output.duration.or(media.duration);
        first.width = inspection.output.width;
        first.height = inspection.output.height;
        first.fps = inspection.output.fps;
        first.video_codec = inspection.output.video_codec;
        first.audio_codec = inspection.output.audio_codec;
        first.sample_rate = inspection.output.sample_rate;
        first.channels = inspection.output.channels;
        first.bitrate = inspection.output.bitrate.map(|rate| rate as f64 / 1000.0);
    }
}

fn parse_probe(data: &Value, path: PathBuf, extension: String, bytes: u64) -> Result<Inspection> {
    use crate::downloader::clean;

    let streams: Vec<_> = data["streams"]
        .as_array()
        .ok_or_else(|| AppError::new("invalidMedia"))?
        .iter()
        .take(200)
        .filter_map(|item| {
            let codec = clean(&item["codec_name"], 60)?;
            let kind = clean(&item["codec_type"], 20)?;
            Some(Stream {
                index: u32::try_from(item["index"].as_u64()?).ok()?,
                kind,
                codec,
                width: dimension(&item["width"]),
                height: dimension(&item["height"]),
                fps: fraction(&item["avg_frame_rate"]).or_else(|| fraction(&item["r_frame_rate"])),
                bitrate: numeric(&item["bit_rate"]),
                channels: dimension(&item["channels"]),
                sample_rate: dimension(&item["sample_rate"]),
                attached: item["disposition"]["attached_pic"].as_u64() == Some(1),
                color_space: clean(&item["color_space"], 30),
                color_transfer: clean(&item["color_transfer"], 30),
                pixel_format: clean(&item["pix_fmt"], 30),
                language: clean(&item["tags"]["language"], 30),
            })
        })
        .collect();
    let video = streams
        .iter()
        .find(|item| item.kind == "video" && !item.attached);
    let audio = streams.iter().find(|item| item.kind == "audio");
    if video.is_none() && audio.is_none() {
        return Err(AppError::new("invalidMedia"));
    }
    let format = &data["format"];
    let output = Output {
        path,
        extension,
        bytes,
        duration: number(&format["duration"]).or_else(|| {
            data["streams"]
                .as_array()?
                .iter()
                .filter_map(|stream| number(&stream["duration"]))
                .max_by(f64::total_cmp)
        }),
        width: video.and_then(|item| item.width),
        height: video.and_then(|item| item.height),
        fps: video.and_then(|item| item.fps),
        video_codec: video.map(|item| item.codec.clone()),
        audio_codec: audio.map(|item| item.codec.clone()),
        bitrate: numeric(&format["bit_rate"]),
        sample_rate: audio.and_then(|item| item.sample_rate),
        channels: audio.and_then(|item| item.channels),
        color_space: video.and_then(|item| item.color_space.clone()),
        color_transfer: video.and_then(|item| item.color_transfer.clone()),
        pixel_format: video.and_then(|item| item.pixel_format.clone()),
    };
    let title =
        clean(&format["tags"]["title"], 300).or_else(|| clean(&format["tags"]["TITLE"], 300));
    let artist =
        clean(&format["tags"]["artist"], 200).or_else(|| clean(&format["tags"]["ARTIST"], 200));
    Ok(Inspection {
        output,
        streams,
        title,
        artist,
    })
}

pub async fn open_local(
    runtime: &Runtime,
    path: &Path,
    cancel: &CancellationToken,
) -> Result<MediaInfo> {
    let path = local_media(path)?;
    let inspection = inspect(runtime, &path, cancel).await?;
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("media");
    Ok(MediaInfo {
        track_url: None,
        track_preview_only: false,
        track_audio: None,
        track_details: None,
        key: uuid::Uuid::new_v4().to_string(),
        source: Source::Local {
            path: display_path(&path),
        },
        id: None,
        title: inspection.title.clone().unwrap_or_else(|| name.to_owned()),
        author: inspection.artist.clone(),
        date: None,
        duration: inspection.output.duration,
        start_hint: None,
        platform: "Local".into(),
        formats: inspection.formats(),
        thumbnails: Vec::new(),
        subtitles: Vec::new(),
        live: false,
    })
}

pub const VIDEO: &[(&str, &str)] = &[
    ("h264", "libx264"),
    ("hevc", "libx265"),
    ("av1", "libaom-av1"),
    ("vp8", "libvpx"),
    ("vp9", "libvpx-vp9"),
    ("mpeg4", "mpeg4"),
    ("prores", "prores_ks"),
    ("ffv1", "ffv1"),
];
const AUDIO: &[(&str, &str)] = &[
    ("mp3", "libmp3lame"),
    ("aac", "aac"),
    ("flac", "flac"),
    ("pcm_s16le", "pcm_s16le"),
    ("opus", "libopus"),
    ("vorbis", "libvorbis"),
    ("alac", "alac"),
    ("ac3", "ac3"),
    ("mp2", "mp2"),
];

pub fn codec_id(raw: &str) -> &str {
    match raw.split('.').next().unwrap_or(raw) {
        "avc1" | "avc3" => "h264",
        "hev1" | "hvc1" => "hevc",
        "av01" => "av1",
        "vp08" => "vp8",
        "vp09" => "vp9",
        "mp4a" => "aac",
        "mp4v" => "mpeg4",
        codec => codec,
    }
}

pub fn compatible(ext: &str, video: Option<&str>, audio: Option<&str>) -> bool {
    let (videos, audios): (&[&str], &[&str]) = match ext {
        "mp4" => (
            &["h264", "hevc", "av1", "vp9", "mpeg4", "mjpeg"],
            &["aac", "mp3", "alac", "ac3", "eac3", "opus"],
        ),
        "webm" => (&["av1", "vp8", "vp9"], &["opus", "vorbis"]),
        "mov" => (
            &["h264", "hevc", "mpeg4", "mjpeg", "prores"],
            &["aac", "mp3", "alac", "pcm_s16le", "pcm_s24le", "ac3"],
        ),
        "avi" => (
            &["mpeg4", "mjpeg", "h264", "ffv1", "mpeg2video"],
            &["mp3", "pcm_s16le", "pcm_s24le", "ac3"],
        ),
        "ts" => (
            &["h264", "hevc", "mpeg2video"],
            &["aac", "mp2", "mp3", "ac3", "eac3"],
        ),
        "mkv" => return true,
        "mka" => return video.is_none(),
        "mp3" => (&[], &["mp3"]),
        "m4a" | "alac" => (&[], &["aac", "alac"]),
        "aac" => (&[], &["aac"]),
        "flac" => (&[], &["flac"]),
        "wav" => (
            &[],
            &["pcm_s16le", "pcm_s24le", "pcm_s32le", "pcm_f32le", "pcm_u8"],
        ),
        "opus" => (&[], &["opus"]),
        "ogg" => (&[], &["vorbis", "opus", "flac"]),
        _ => return false,
    };
    video.is_none_or(|item| item == "unknown" || videos.contains(&codec_id(item)))
        && audio.is_none_or(|item| item == "unknown" || audios.contains(&codec_id(item)))
}

fn audio_target(ext: &str) -> Option<&'static str> {
    match ext {
        "m4a" | "aac" => Some("aac"),
        "mp3" => Some("mp3"),
        "flac" => Some("flac"),
        "wav" => Some("pcm_s16le"),
        "opus" => Some("opus"),
        "ogg" => Some("vorbis"),
        "alac" => Some("alac"),
        _ => None,
    }
}

pub fn effective_extension<'a>(options: &'a Options, source_codec: Option<&str>) -> &'a str {
    match options.container.as_str() {
        "alac" => "m4a",
        "source" if options.mode.audio() => match source_codec.map(codec_id) {
            Some("mp3") => "mp3",
            Some("aac" | "alac") => "m4a",
            Some("opus") => "opus",
            Some("vorbis") => "ogg",
            Some("flac") => "flac",
            Some("pcm_s16le" | "pcm_s24le" | "pcm_s32le" | "pcm_f32le" | "pcm_u8") => "wav",
            _ => "mka",
        },
        ext => ext,
    }
}

fn encoder<'a>(table: &'a [(&str, &str)], codec: &str) -> Option<&'a str> {
    table
        .iter()
        .find(|(name, _)| *name == codec)
        .map(|(_, encoder)| *encoder)
}

fn check_encoder(caps: &Capabilities, table: &[(&str, &str)], codec: &str) -> Result<()> {
    if encoder(table, codec).is_some_and(|encoder| caps.encoders.iter().any(|name| name == encoder))
    {
        return Ok(());
    }
    Err(AppError::detail("encoder", codec.to_string()))
}

pub fn validate_options(spec: &TaskSpec, caps: &Capabilities) -> Result<()> {
    let options = &spec.options;
    let video = &options.video;
    let audio = &options.audio;
    let image = &options.image;
    let valid_dimension =
        |value: Option<u32>| value.is_none_or(|value| (16..=8192).contains(&value));
    if !valid_dimension(video.width)
        || !valid_dimension(video.height)
        || !valid_dimension(image.width)
        || !valid_dimension(image.height)
        || video
            .fps
            .is_some_and(|fps| !fps.is_finite() || !(1.0..=240.0).contains(&fps))
        || video
            .bitrate
            .is_some_and(|rate| !(64..=200_000).contains(&rate))
        || video.max_size_mib.is_some_and(|size| {
            !(0.5..=8192.0).contains(&size) || !options.mode.video() || spec.duration.is_none()
        })
        || audio
            .bitrate
            .is_some_and(|rate| !(8..=1500).contains(&rate))
        || audio
            .channels
            .is_some_and(|channels| !(1..=8).contains(&channels))
        || audio
            .sample_rate
            .is_some_and(|rate| !(8000..=192_000).contains(&rate))
        || video.quality.is_some_and(|value| value > 51)
        || image
            .quality
            .is_some_and(|value| !(1..=100).contains(&value))
        || image.time.is_some_and(|time| {
            !time.is_finite()
                || time < 0.0
                || spec.duration.is_some_and(|duration| time >= duration)
        })
        || audio.tags.entries().iter().any(|(_, value)| {
            value
                .as_ref()
                .is_some_and(|value| value.len() > 512 || value.chars().any(char::is_control))
        })
        || !matches!(
            video.hardware.as_deref(),
            None | Some("cpu" | "auto" | "nvenc" | "qsv" | "amf")
        )
        || !matches!(
            video.rate_control.as_deref(),
            None | Some("auto" | "cbr" | "vbr" | "quality")
        )
        || !matches!(
            video.speed.as_deref(),
            None | Some("veryfast" | "fast" | "medium" | "slow")
        )
        || (video.interpolate && (video.fps.is_none() || !caps.frame_interpolation))
        || (video.tone_map && !caps.tone_mapping)
    {
        return Err(AppError::new("invalidOptions"));
    }
    if options.mode.clip() {
        options
            .trim
            .ok_or_else(|| AppError::new("invalidRange"))?
            .validate(spec.duration)?;
    }
    let ext = effective_extension(options, spec.source_audio.as_deref());
    if options.mode.video() {
        if !matches!(ext, "mp4" | "mkv" | "webm" | "mov" | "avi" | "ts") {
            return Err(AppError::new("invalidOptions"));
        }
        let source_video = spec.source_video.as_deref();
        let source_audio = spec.source_audio.as_deref();
        if !compatible(
            ext,
            video.codec.as_deref().or(source_video),
            audio.codec.as_deref().or(source_audio),
        ) {
            return Err(AppError::detail("incompatible", ext.to_ascii_uppercase()));
        }
        if let Some(codec) = video.codec.as_deref() {
            check_encoder(caps, VIDEO, codec)?;
        }
    }
    if options.mode.audio() && options.container != "source" {
        let codec =
            audio_target(&options.container).ok_or_else(|| AppError::new("invalidOptions"))?;
        check_encoder(caps, AUDIO, codec)?;
    }
    if let Some(codec) = audio.codec.as_deref() {
        check_encoder(caps, AUDIO, codec)?;
    }
    if options.mode.audio() && audio.cover && !matches!(ext, "mp3" | "flac" | "m4a") {
        return Err(AppError::new("coverFormat"));
    }
    if options.mode.image() {
        match ext {
            "source"
                if options.mode == Mode::Thumbnail
                    && image.width.is_none()
                    && image.height.is_none() => {}
            "jpg" => check_encoder(caps, &[("mjpeg", "mjpeg")], "mjpeg")?,
            "png" => check_encoder(caps, &[("png", "png")], "png")?,
            "webp" => check_encoder(caps, &[("webp", "libwebp")], "webp")?,
            "avif" => check_encoder(caps, VIDEO, "av1")?,
            _ => return Err(AppError::new("invalidOptions")),
        }
    }
    if options.mode == Mode::Subtitle && !matches!(ext, "srt" | "vtt" | "ass") {
        return Err(AppError::new("invalidOptions"));
    }
    if let Some(application) = options.subtitle.application.as_deref() {
        if options.mode != Mode::Video || !matches!(spec.source, Source::Remote { .. }) {
            return Err(AppError::new("invalidOptions"));
        }
        match application {
            "embed" if matches!(ext, "mp4" | "mkv" | "mov") => {}
            "burn" if caps.burn_subtitles => {}
            _ => return Err(AppError::new("subtitleFormat")),
        }
    }
    Ok(())
}

pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\xFF\xD8\xFF") {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1A\n") {
        Some("png")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.get(4..12) == Some(b"ftypavif") {
        Some("avif")
    } else {
        None
    }
}

pub async fn get_image(
    runtime: &Runtime,
    url: &str,
    work: &Path,
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    let bytes = runtime.get(url, 16 * 1024 * 1024, cancel).await?;
    let ext = image_extension(&bytes).ok_or_else(|| AppError::new("invalidImage"))?;
    let dest = work.join(format!("original-image.{ext}"));
    tokio::fs::write(&dest, bytes)
        .await
        .map_err(|_| AppError::new("write"))?;
    Ok(dest)
}

pub async fn preview(
    runtime: &Runtime,
    input: &Path,
    seek: Option<f64>,
    cancel: &CancellationToken,
) -> Result<String> {
    let mut cmd = ffmpeg(runtime)?;
    input_args(&mut cmd, input, seek);
    cmd.args([
        "-map",
        "0:v:0",
        "-frames:v",
        "1",
        "-vf",
        "scale=min(iw\\,640):-2",
        "-threads",
        "1",
        "-c:v",
        "mjpeg",
        "-q:v",
        "6",
        "-f",
        "image2pipe",
        "pipe:1",
    ]);
    let bytes = processes::capture(&mut cmd, cancel, Duration::from_secs(20), 512_000).await?;
    if image_extension(&bytes) != Some("jpg") {
        return Err(AppError::new("invalidImage"));
    }
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[derive(Clone, Copy)]
pub struct ImagePlan {
    pub time: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub quality: Option<u8>,
}

pub async fn write_image(
    runtime: &Runtime,
    input: &Path,
    output: &Path,
    plan: ImagePlan,
    cancel: &CancellationToken,
) -> Result<()> {
    let mut cmd = ffmpeg(runtime)?;
    input_args(&mut cmd, input, plan.time);
    cmd.args(["-map", "0:v:0", "-frames:v", "1", "-threads", "1"]);
    if !output.extension().is_some_and(|ext| ext == "avif") {
        cmd.args(["-update", "1"]);
    }
    if let Some(scale) = scale(plan.width, plan.height) {
        cmd.args(["-vf", &scale]);
    }
    match output.extension().and_then(|ext| ext.to_str()) {
        Some("jpg") => {
            let quality = plan.quality.unwrap_or(90).min(100);
            cmd.args([
                "-c:v",
                "mjpeg",
                "-q:v",
                &(2 + (100 - quality) / 4).to_string(),
            ]);
        }
        Some("png") => {
            cmd.args(["-c:v", "png"]);
        }
        Some("webp") => {
            cmd.args([
                "-c:v",
                "libwebp",
                "-quality",
                &plan.quality.unwrap_or(90).to_string(),
            ]);
        }
        Some("avif") => {
            cmd.args([
                "-c:v",
                "libaom-av1",
                "-still-picture",
                "1",
                "-cpu-used",
                "6",
                "-crf",
                "26",
            ]);
        }
        _ => return Err(AppError::new("invalidOptions")),
    }
    cmd.arg(display_path(output));
    processes::capture(&mut cmd, cancel, Duration::from_secs(90), 2048).await?;
    Ok(())
}

fn ffmpeg(runtime: &Runtime) -> Result<Command> {
    let mut cmd = runtime.process("ffmpeg")?;
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-filter_threads",
        "1",
        "-y",
    ]);
    Ok(cmd)
}

fn input_args(cmd: &mut Command, input: &Path, seek: Option<f64>) {
    if let Some(seek) = seek {
        cmd.args(["-ss", &format!("{seek:.3}")]);
    }
    cmd.args([
        "-protocol_whitelist",
        "file,pipe",
        "-format_whitelist",
        MEDIA_DEMUXERS,
        "-i",
    ])
    .arg(display_path(input));
}

fn scale(width: Option<u32>, height: Option<u32>) -> Option<String> {
    match (width, height) {
        (Some(width), Some(height)) => Some(format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2"
        )),
        (Some(width), None) => Some(format!("scale={}:-2", width & !1)),
        (None, Some(height)) => Some(format!("scale=-2:{}", height & !1)),
        _ => None,
    }
}

pub struct Processing<'a> {
    pub path: &'a Path,
    pub inspection: &'a Inspection,
    pub cover: Option<&'a Path>,
    pub captions: Option<&'a Path>,
    pub destination: &'a Path,
    pub spec: &'a TaskSpec,
    pub trim: Option<Trim>,
}

pub async fn process(
    runtime: &Runtime,
    request: Processing<'_>,
    settings: &Settings,
    cancel: &CancellationToken,
    mut progress_event: impl FnMut(Progress) + Send,
) -> Result<Output> {
    let Processing {
        path,
        inspection,
        cover,
        captions,
        destination,
        spec,
        trim,
    } = request;
    let options = &spec.options;
    let video_opts = &options.video;
    let audio_opts = &options.audio;
    let source_video = selected_stream(
        inspection,
        &spec.source,
        video_opts.format_id.as_deref(),
        "video",
    );
    let source_audio = selected_stream(
        inspection,
        &spec.source,
        audio_opts.format_id.as_deref(),
        "audio",
    );
    let ext = effective_extension(options, source_audio.map(|item| item.codec.as_str()));
    let precise_trim = trim.is_some_and(|range| !range.fast);
    let mut cmd = ffmpeg(runtime)?;
    cmd.args(["-progress", "pipe:1", "-stats_period", "0.25", "-nostats"]);
    input_args(&mut cmd, path, trim.map(|range| range.start));
    if let Some(cover) = cover {
        input_args(&mut cmd, cover, None);
    }
    let subtitle_mode = options.subtitle.application.as_deref();
    if let (Some("embed"), Some(captions)) = (subtitle_mode, captions) {
        cmd.args(["-protocol_whitelist", "file,pipe", "-f", "srt", "-i"])
            .arg(display_path(captions));
    }
    if let Some(trim) = trim {
        cmd.args(["-t", &format!("{:.3}", trim.length())]);
    }

    let use_video = options.mode.video();
    let use_audio = options.mode.audio() || (use_video && source_audio.is_some());
    let mut target_video = None;
    let mut target_audio = None;
    let caps = runtime.capabilities(cancel).await?;

    if use_video {
        let stream = source_video.ok_or_else(|| AppError::new("noVideo"))?;
        cmd.args(["-map", &format!("0:{}", stream.index)]);
        let mut filters = Vec::new();
        if video_opts.tone_map {
            if !matches!(
                stream.color_transfer.as_deref(),
                Some("smpte2084" | "arib-std-b67")
            ) {
                return Err(AppError::new("notHdr"));
            }
            filters.push("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=mobius,zscale=t=bt709:m=bt709:r=tv,format=yuv420p".to_owned());
            cmd.args([
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-colorspace",
                "bt709",
            ]);
        }
        if let Some(scale) = scale(video_opts.width, video_opts.height) {
            filters.push(scale);
        }
        if let Some(fps) = video_opts.fps {
            filters.push(if video_opts.interpolate {
                format!("minterpolate=fps={fps:.6}")
            } else {
                format!("fps={fps:.6}")
            });
        }
        if let (Some("burn"), Some(captions)) = (subtitle_mode, captions) {
            let name = captions
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| crate::validate::format_id(name))
                .ok_or_else(|| AppError::new("subtitleFormat"))?;
            let dir = captions
                .parent()
                .ok_or_else(|| AppError::new("subtitleFormat"))?;
            cmd.current_dir(dir);
            filters.push(format!("subtitles=filename={name}"));
        }
        let codec = video_opts.codec.as_deref().unwrap_or(&stream.codec);
        let transcode = codec != stream.codec
            || !filters.is_empty()
            || precise_trim
            || video_opts.bitrate.is_some()
            || video_opts.quality.is_some()
            || matches!(
                video_opts.hardware.as_deref(),
                Some("nvenc" | "qsv" | "amf")
            );
        target_video = Some(codec);
        if transcode {
            let mut name = encoder(VIDEO, codec)
                .ok_or_else(|| AppError::detail("encoder", codec.to_owned()))?
                .to_string();
            if let Some(hardware @ ("nvenc" | "qsv" | "amf")) = video_opts.hardware.as_deref() {
                name = format!("{codec}_{hardware}");
            }
            if !caps.encoders.contains(&name) {
                return Err(AppError::detail("encoder", name));
            }
            cmd.args(["-c:v", &name, "-threads:v", &settings.threads.to_string()]);
            if name == "libx264"
                && (video_opts.tone_map
                    || !matches!(
                        stream.color_transfer.as_deref(),
                        Some("smpte2084" | "arib-std-b67")
                    ))
            {
                if filters.is_empty()
                    && (stream.width.is_some_and(|value| value % 2 != 0)
                        || stream.height.is_some_and(|value| value % 2 != 0))
                {
                    filters.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into());
                }
                cmd.args(["-pix_fmt", "yuv420p"]);
            }
            if !filters.is_empty() {
                cmd.args(["-vf", &filters.join(",")]);
            }
            apply_rate_control(&mut cmd, &name, video_opts);
        } else {
            cmd.args(["-c:v", "copy"]);
        }
    }
    if use_audio {
        let stream = source_audio.ok_or_else(|| AppError::new("noAudio"))?;
        cmd.args(["-map", &format!("0:{}", stream.index)]);
        let codec = if options.mode.audio() {
            audio_target(&options.container).unwrap_or(&stream.codec)
        } else {
            audio_opts.codec.as_deref().unwrap_or(&stream.codec)
        };
        target_audio = Some(codec);
        let transcode = codec != stream.codec
            || precise_trim && options.mode.audio()
            || audio_opts.bitrate.is_some()
            || audio_opts.sample_rate.is_some()
            || audio_opts.channels.is_some()
            || audio_opts.normalize;
        if transcode {
            check_encoder(&caps, AUDIO, codec)?;
            let name = encoder(AUDIO, codec).ok_or_else(|| AppError::new("encoder"))?;
            cmd.args(["-c:a", name]);
            if let Some(rate) = audio_opts
                .bitrate
                .filter(|_| !matches!(codec, "flac" | "alac" | "pcm_s16le"))
            {
                cmd.args(["-b:a", &format!("{rate}k")]);
            }
            if let Some(rate) = audio_opts.sample_rate {
                cmd.args(["-ar", &rate.to_string()]);
            }
            if let Some(channels) = audio_opts.channels {
                cmd.args(["-ac", &channels.to_string()]);
            }
            if audio_opts.normalize {
                cmd.args(["-af", "loudnorm=I=-16:TP=-1.5:LRA=11"]);
            }
        } else {
            cmd.args(["-c:a", "copy"]);
        }
    }
    if !compatible(ext, target_video, target_audio) {
        return Err(AppError::detail("incompatible", ext.to_ascii_uppercase()));
    }
    if cover.is_some() {
        cmd.args([
            "-map",
            "1:v:0",
            "-c:v",
            "copy",
            "-disposition:v:0",
            "attached_pic",
        ]);
    }
    if subtitle_mode == Some("embed") && captions.is_some() {
        cmd.args([
            "-map",
            if cover.is_some() { "2:s:0" } else { "1:s:0" },
            "-c:s",
            if ext == "mkv" { "srt" } else { "mov_text" },
        ]);
    }
    for (key, value) in audio_opts.tags.entries() {
        if let Some(value) = value {
            cmd.arg("-metadata").arg(format!("{key}={value}"));
        }
    }
    if matches!(ext, "mp4" | "m4a" | "mov") {
        cmd.args(["-movflags", "+faststart"]);
    }
    cmd.arg(display_path(destination));
    let duration = trim
        .map(Trim::length)
        .or(inspection.output.duration)
        .or(spec.duration);
    let mut last = Progress::default();
    processes::stream(&mut cmd, cancel, Duration::from_secs(12 * 3600), |line| {
        if read_progress(line, duration, &mut last) {
            progress_event(last.clone());
        }
    })
    .await?;
    let inspection = inspect(runtime, destination, cancel).await?;
    if subtitle_mode == Some("embed")
        && !inspection
            .streams
            .iter()
            .any(|item| item.kind == "subtitle")
    {
        return Err(AppError::new("verify"));
    }
    let result = inspection.output;
    verify_output(&result, options, trim, target_video, target_audio)?;
    Ok(result)
}

fn selected_stream<'a>(
    input: &'a Inspection,
    source: &Source,
    choice: Option<&str>,
    kind: &str,
) -> Option<&'a Stream> {
    if matches!(source, Source::Local { .. })
        && let Some(index) = choice
            .and_then(|id| id.strip_prefix("stream-"))
            .and_then(|index| index.parse::<u32>().ok())
    {
        return input
            .streams
            .iter()
            .find(|stream| stream.index == index && stream.kind == kind && !stream.attached);
    }
    match kind {
        "video" => input.video(),
        _ => input.audio(),
    }
}

fn apply_rate_control(cmd: &mut Command, name: &str, opts: &crate::domain::VideoOptions) {
    if let Some(bitrate) = opts.bitrate {
        cmd.args(["-b:v", &format!("{bitrate}k")]);
        match opts.rate_control.as_deref() {
            Some("cbr") => {
                cmd.args([
                    "-minrate",
                    &format!("{bitrate}k"),
                    "-maxrate",
                    &format!("{bitrate}k"),
                    "-bufsize",
                    &format!("{}k", bitrate * 2),
                ]);
                if name == "libx264" {
                    cmd.args(["-x264-params", "nal-hrd=cbr"]);
                }
            }
            Some("vbr") => {
                cmd.args([
                    "-maxrate",
                    &format!("{}k", bitrate * 2),
                    "-bufsize",
                    &format!("{}k", bitrate * 4),
                ]);
            }
            _ => {}
        }
    }
    if matches!(name, "libx264" | "libx265") {
        cmd.args(["-preset", opts.speed.as_deref().unwrap_or("fast")]);
    }
    if matches!(name, "libvpx" | "libvpx-vp9" | "libaom-av1") {
        cmd.args(["-cpu-used", "5"]);
    }
    if let Some(quality) = opts
        .quality
        .or_else(|| (opts.bitrate.is_none() && name == "libaom-av1").then_some(31))
        && matches!(
            name,
            "libx264" | "libx265" | "libvpx" | "libvpx-vp9" | "libaom-av1"
        )
    {
        cmd.args(["-crf", &quality.to_string()]);
        if opts.bitrate.is_none() && matches!(name, "libvpx-vp9" | "libaom-av1") {
            cmd.args(["-b:v", "0"]);
        }
    }
}

pub fn read_progress(line: &str, duration: Option<f64>, progress: &mut Progress) -> bool {
    let Some((key, value)) = line.split_once('=') else {
        return false;
    };
    match key {
        "out_time_us" => {
            if let Ok(microseconds) = value.parse::<i64>() {
                let seconds = (microseconds.max(0) as f64) / 1_000_000.0;
                progress.elapsed = Some(seconds);
                progress.ratio = duration
                    .filter(|seconds| *seconds > 0.0)
                    .map(|length| (seconds / length).clamp(0.0, 1.0));
            }
        }
        "speed" => {
            progress.speed = value
                .trim()
                .strip_suffix('x')
                .and_then(|number| number.trim().parse::<f64>().ok())
                .filter(|speed| speed.is_finite() && *speed > 0.0);
            progress.eta = progress
                .speed
                .zip(duration.zip(progress.elapsed))
                .map(|(speed, (duration, elapsed))| (duration - elapsed).max(0.0) / speed);
        }
        "progress" => return true,
        _ => {}
    }
    false
}

fn verify_output(
    result: &Output,
    options: &Options,
    trim: Option<Trim>,
    video: Option<&str>,
    audio: Option<&str>,
) -> Result<()> {
    let wrong_video = video.is_some_and(|codec| result.video_codec.as_deref() != Some(codec));
    let wrong_audio = audio.is_some_and(|codec| result.audio_codec.as_deref() != Some(codec));
    let wrong_fps = options.mode.video()
        && options
            .video
            .fps
            .zip(result.fps)
            .is_some_and(|(wanted, actual)| (wanted - actual).abs() > wanted.max(actual) * 0.08)
        && result.duration.is_none_or(|duration| duration >= 1.0);
    let wrong_dimensions = options.mode.video()
        && [
            (options.video.width, result.width),
            (options.video.height, result.height),
        ]
        .iter()
        .any(|(wanted, actual)| {
            wanted.is_some_and(|wanted| actual.is_none_or(|actual| actual > wanted))
        });
    let wrong_duration = trim
        .filter(|trim| !trim.fast)
        .zip(result.duration)
        .is_some_and(|(trim, duration)| {
            let tolerance = result
                .fps
                .filter(|fps| *fps > 0.0)
                .map_or(0.18, |fps| (2.0 / fps).max(0.18));
            (trim.length() - duration).abs() > tolerance
        });
    if result.bytes == 0
        || wrong_video
        || wrong_audio
        || wrong_fps
        || wrong_dimensions
        || wrong_duration
    {
        return Err(AppError::detail(
            "verify",
            format!(
                "stream={}, size={}, fps={}, duration={}",
                !(wrong_video || wrong_audio),
                !wrong_dimensions,
                !wrong_fps,
                !wrong_duration
            ),
        ));
    }
    Ok(())
}

pub fn choose_source(
    info: &MediaInfo,
    options: &Options,
) -> Result<(Option<String>, Option<String>, Option<String>)> {
    let local = matches!(info.source, Source::Local { .. });
    let find = |id: Option<&str>, video: bool| {
        let mut formats = info.formats.iter().filter(|row| {
            if video {
                row.video_codec.is_some()
            } else {
                row.audio_codec.is_some()
            }
        });
        if let Some(id) = id {
            formats.find(|format| format.id == id)
        } else if video || local {
            formats.next()
        } else {
            let candidates: Vec<_> = formats.collect();
            candidates
                .iter()
                .find(|format| format.video_codec.is_none())
                .copied()
                .or_else(|| candidates.first().copied())
        }
    };
    let selected_video = find(options.video.format_id.as_deref(), true);
    let selected_audio = find(options.audio.format_id.as_deref(), false);
    if (options.mode.video() || options.mode == Mode::Frame) && selected_video.is_none() {
        return Err(AppError::new("noVideo"));
    }
    if options.mode.audio() && selected_audio.is_none() {
        return Err(AppError::new("noAudio"));
    }
    let video_codec = selected_video.and_then(|item| item.video_codec.clone());
    let audio_codec = if options.mode.video() {
        selected_video
            .and_then(|item| item.audio_codec.clone())
            .or_else(|| selected_audio.and_then(|item| item.audio_codec.clone()))
    } else {
        selected_audio.and_then(|item| item.audio_codec.clone())
    };
    let choice = if local
        || options.mode.image() && options.mode != Mode::Frame
        || options.mode == Mode::Subtitle
    {
        None
    } else if options.mode.audio() {
        selected_audio.map(|audio| audio.id.clone())
    } else {
        selected_video.map(|video| {
            if video.audio_codec.is_none()
                && let Some(audio) = selected_audio.filter(|audio| audio.video_codec.is_none())
            {
                format!("{}+{}", video.id, audio.id)
            } else {
                video.id.clone()
            }
        })
    };
    Ok((choice, video_codec, audio_codec))
}

pub fn processing_stage(options: &Options) -> Stage {
    if options.mode.clip() || options.mode == Mode::Frame {
        Stage::Trimming
    } else if options.audio.cover
        || options
            .audio
            .tags
            .entries()
            .iter()
            .any(|(_, value)| value.is_some())
    {
        Stage::WritingMetadata
    } else {
        Stage::Converting
    }
}

pub fn output_name(base: &str, ext: &str) -> OsString {
    format!(
        "{}.{}",
        crate::validate::safe_basename(base, Some(ext)),
        ext
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_container_combinations_and_aliases() {
        assert!(compatible("mp4", Some("avc1.4d4020"), Some("mp4a.40.2")));
        assert!(!compatible("webm", Some("h264"), Some("aac")));
        assert!(compatible("webm", Some("vp09.00.31"), Some("opus")));
        assert!(compatible("mka", None, Some("opus")));
    }

    #[test]
    fn parses_ffmpeg_time_and_speed() {
        let mut progress = Progress::default();
        assert!(!read_progress(
            "out_time_us=2500000",
            Some(5.0),
            &mut progress
        ));
        assert!(!read_progress("speed=2.0x", Some(5.0), &mut progress));
        assert!(read_progress("progress=continue", Some(5.0), &mut progress));
        assert_eq!(progress.ratio, Some(0.5));
        assert_eq!(progress.eta, Some(1.25));
    }
}
