use crate::domain::{
    AppError, MediaFormat, MediaInfo, PlaylistItem, Progress, Result, Settings, Source, Stage,
    Subtitle, TaskSpec, Thumbnail, Trim,
};
use crate::processes;
use crate::runtime::Runtime;
use crate::validate::{format_id, media_url, start_hint};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const JSON_LIMIT: usize = 12 * 1024 * 1024;

pub async fn analyze(
    runtime: &Runtime,
    raw: &str,
    settings: &Settings,
    cancel: &CancellationToken,
) -> Result<MediaInfo> {
    let url = media_url(raw)?;
    let mut cmd = runtime.downloader(settings.timeout, settings.retries.min(1))?;
    cmd.args([
        "--dump-single-json",
        "--skip-download",
        "--no-playlist",
        "--",
        url.as_str(),
    ]);
    let bytes = processes::capture(&mut cmd, cancel, Duration::from_secs(65), JSON_LIMIT).await?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| AppError::new("metadata"))?;
    let mut info = parse_media(&data, url.as_str())?;
    info.start_hint = start_hint(&url).or_else(|| positive(&data["start_time"]));
    Ok(info)
}

pub(crate) fn parse_media(data: &Value, url: &str) -> Result<MediaInfo> {
    if data["has_drm"].as_bool() == Some(true) {
        return Err(AppError::new("access"));
    }
    if data.get("entries").is_some() {
        return Err(AppError::new("playlist"));
    }

    let mut formats = Vec::new();
    if let Some(entries) = data["formats"].as_array() {
        formats.extend(entries.iter().rev().filter_map(parse_format).take(220));
    }
    if formats.is_empty()
        && let Some(format) = parse_format(data)
    {
        formats.push(format);
    }
    let mut thumbnails = Vec::new();
    if let Some(items) = data["thumbnails"].as_array() {
        for entry in items.iter().rev().take(100) {
            if let Some(url) = entry["url"]
                .as_str()
                .and_then(|value| media_url(value).ok())
                && !thumbnails
                    .iter()
                    .any(|item: &Thumbnail| item.url == url.as_str())
            {
                thumbnails.push(Thumbnail {
                    url: url.to_string(),
                    width: uint(&entry["width"]),
                    height: uint(&entry["height"]),
                });
            }
        }
        thumbnails.sort_by(|left, right| {
            let area = |image: &Thumbnail| {
                u64::from(image.width.unwrap_or(0)) * u64::from(image.height.unwrap_or(0))
            };
            area(right).cmp(&area(left))
        });
    }
    if let Some(url) = data["thumbnail"]
        .as_str()
        .and_then(|value| media_url(value).ok())
        && !thumbnails.iter().any(|image| image.url == url.as_str())
    {
        thumbnails.push(Thumbnail {
            url: url.to_string(),
            width: None,
            height: None,
        });
    }
    if formats.is_empty() && thumbnails.is_empty() {
        return Err(AppError::new("noFormat"));
    }

    let mut subtitles = Vec::new();
    for (field, automatic) in [("subtitles", false), ("automatic_captions", true)] {
        let Some(languages) = data[field].as_object() else {
            continue;
        };
        subtitles.extend(
            languages
                .iter()
                .filter(|(language, _)| format_id(language) && !language.contains('.'))
                .take(300)
                .map(|(language, values)| Subtitle {
                    language: language.clone(),
                    name: clean(&values[0]["name"], 100),
                    automatic,
                }),
        );
    }
    let platform = clean(&data["extractor_key"], 100)
        .or_else(|| clean(&data["extractor"], 100))
        .map_or_else(
            || "HTTP".into(),
            |name| {
                if name == "Generic" {
                    "HTTP".into()
                } else {
                    name
                }
            },
        );
    Ok(MediaInfo {
        track_url: None,
        track_preview_only: false,
        track_audio: None,
        track_details: None,
        key: uuid::Uuid::new_v4().to_string(),
        source: Source::Remote { url: url.into() },
        id: clean(&data["id"], 160),
        title: clean(&data["title"], 500).unwrap_or_else(|| "media".into()),
        author: clean(&data["uploader"], 250)
            .or_else(|| clean(&data["channel"], 250))
            .or_else(|| clean(&data["artist"], 250)),
        date: clean(&data["upload_date"], 16)
            .filter(|date| date.len() == 8 && date.bytes().all(|ch| ch.is_ascii_digit())),
        duration: positive(&data["duration"]),
        start_hint: None,
        platform,
        formats,
        thumbnails,
        subtitles,
        live: data["is_live"].as_bool().unwrap_or(false)
            || data["live_status"].as_str() == Some("is_live"),
    })
}

fn parse_format(item: &Value) -> Option<MediaFormat> {
    let id = item["format_id"]
        .as_str()
        .filter(|value| format_id(value))?;
    if item["has_drm"].as_bool() == Some(true) || item["protocol"].as_str() == Some("mhtml") {
        return None;
    }
    let ext = clean(&item["ext"], 20).unwrap_or_default();
    let mut video_codec = codec(&item["vcodec"]);
    let mut audio_codec = codec(&item["acodec"]);
    // Generic direct links often omit stream metadata. A subsequent FFprobe checks actual streams.
    if item["vcodec"].is_null() && item["acodec"].is_null() {
        if matches!(
            ext.as_str(),
            "mp3" | "opus" | "wav" | "m4a" | "aac" | "flac" | "ogg"
        ) {
            audio_codec = Some("unknown".into());
        } else if matches!(
            ext.as_str(),
            "mp4" | "webm" | "mkv" | "mov" | "avi" | "ts" | "m4v"
        ) {
            video_codec = Some("unknown".into());
            audio_codec = Some("unknown".into());
        }
    }
    if video_codec.is_none() && audio_codec.is_none() {
        return None;
    }
    let known = item["filesize"].as_u64();
    let bytes = known.or_else(|| item["filesize_approx"].as_u64());
    Some(MediaFormat {
        id: id.into(),
        ext,
        width: uint(&item["width"]),
        height: uint(&item["height"]),
        fps: positive(&item["fps"]),
        video_codec,
        audio_codec,
        bitrate: positive(&item["tbr"]),
        audio_bitrate: positive(&item["abr"]),
        bytes,
        estimated: known.is_none() && bytes.is_some(),
        language: clean(&item["language"], 40),
        dynamic_range: clean(&item["dynamic_range"], 40),
        sample_rate: uint(&item["asr"]),
        channels: uint(&item["audio_channels"]),
    })
}

fn codec(value: &Value) -> Option<String> {
    clean(value, 60).filter(|codec| codec != "none")
}

pub fn clean(value: &Value, max: usize) -> Option<String> {
    let text: String = value
        .as_str()?
        .chars()
        .filter(|char| !char.is_control())
        .take(max)
        .collect();
    (!text.trim().is_empty()).then_some(text)
}

fn positive(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|number| number.is_finite() && *number > 0.0)
}

fn uint(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .filter(|number| *number > 0)
}

pub async fn playlist(
    runtime: &Runtime,
    raw: &str,
    settings: &Settings,
    cancel: &CancellationToken,
) -> Result<Vec<PlaylistItem>> {
    let url = media_url(raw)?;
    let mut cmd = runtime.downloader(settings.timeout, settings.retries.min(1))?;
    cmd.args([
        "--dump-single-json",
        "--skip-download",
        "--flat-playlist",
        "--yes-playlist",
        "--playlist-end",
        "200",
        "--",
        url.as_str(),
    ]);
    let bytes = processes::capture(&mut cmd, cancel, Duration::from_secs(70), JSON_LIMIT).await?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| AppError::new("metadata"))?;
    let entries = data["entries"]
        .as_array()
        .ok_or_else(|| AppError::new("playlist"))?;
    let items: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            let title = clean(&entry["title"], 500)?;
            let url = entry["webpage_url"]
                .as_str()
                .or_else(|| entry["url"].as_str())
                .and_then(|url| media_url(url).ok())
                .or_else(|| {
                    if entry["ie_key"].as_str() != Some("Youtube") {
                        return None;
                    }
                    let id = entry["id"].as_str().filter(|id| format_id(id))?;
                    media_url(&format!("https://www.youtube.com/watch?v={id}")).ok()
                })?;
            Some(PlaylistItem {
                title,
                url: url.to_string(),
                duration: positive(&entry["duration"]),
            })
        })
        .collect();
    if items.is_empty() {
        return Err(AppError::new("unavailable"));
    }
    Ok(items)
}

pub async fn fetch(
    runtime: &Runtime,
    spec: &TaskSpec,
    work: &Path,
    settings: &Settings,
    cancel: &CancellationToken,
    section: Option<Trim>,
    mut report: impl FnMut(Stage, Progress) + Send,
) -> Result<PathBuf> {
    let Source::Remote { url } = &spec.source else {
        return Err(AppError::new("invalidUrl"));
    };
    let url = media_url(url)?;
    let mut cmd = runtime.downloader(settings.timeout, settings.retries)?;
    cmd.current_dir(work);
    cmd.args([
        "--no-playlist",
        "--no-quiet",
        "--no-simulate",
        "--newline",
        "--progress",
        "--progress-delta",
        "0.25",
        "--progress-template",
        "download:NGY:%(progress)j",
        "--progress-template",
        "postprocess:POST:%(progress.postprocessor)s",
        "--merge-output-format",
        "mkv",
        "--print-to-file",
        "after_move:%(filepath)j",
        "receipt.jsonl",
        "-o",
        "media.%(ext)s",
    ]);
    cmd.arg(if settings.resume {
        "--continue"
    } else {
        "--no-continue"
    });
    if tokio::fs::try_exists(work.join("receipt.jsonl"))
        .await
        .unwrap_or(false)
    {
        if let Ok(path) = read_receipt(work).await {
            return Ok(path);
        }
        let _ = tokio::fs::remove_file(work.join("receipt.jsonl")).await;
    }
    if let Some(format) = spec.selection.as_ref() {
        cmd.args(["--format", format]);
    }
    if let Some(rate) = settings.rate_limit {
        cmd.args(["--limit-rate", &rate.to_string()]);
    }
    if let Some(trim) = section {
        cmd.args([
            "--download-sections",
            &format!("*{:.3}-{:.3}", trim.start, trim.end),
        ]);
    }
    cmd.args(["--", url.as_str()]);
    processes::stream(&mut cmd, cancel, Duration::from_secs(12 * 3600), |line| {
        if let Some(progress) = parse_progress(line) {
            report(Stage::Downloading, progress);
        } else if line.starts_with("POST:Merger") {
            report(Stage::Merging, Progress::default());
        }
    })
    .await?;
    read_receipt(work).await
}

async fn read_receipt(work: &Path) -> Result<PathBuf> {
    let content = tokio::fs::read_to_string(work.join("receipt.jsonl"))
        .await
        .map_err(|_| AppError::new("invalidMedia"))?;
    let line = content
        .lines()
        .last()
        .ok_or_else(|| AppError::new("invalidMedia"))?;
    let name: String = serde_json::from_str(line).map_err(|_| AppError::new("invalidMedia"))?;
    let path = Path::new(&name);
    let path = if path.is_absolute() {
        path.to_owned()
    } else {
        work.join(path)
    };
    let actual = tokio::fs::canonicalize(path)
        .await
        .map_err(|_| AppError::new("invalidMedia"))?;
    let root = tokio::fs::canonicalize(work)
        .await
        .map_err(|_| AppError::new("invalidMedia"))?;
    if !actual.starts_with(&root) || !actual.is_file() {
        return Err(AppError::new("invalidMedia"));
    }
    Ok(actual)
}

pub fn parse_progress(line: &str) -> Option<Progress> {
    let value: Value = serde_json::from_str(line.strip_prefix("NGY:")?).ok()?;
    let received = value["downloaded_bytes"].as_u64();
    let total = value["total_bytes"].as_u64().filter(|value| *value > 0);
    let ratio = received
        .zip(total)
        .map(|(bytes, total)| (bytes as f64 / total as f64).clamp(0.0, 1.0));
    Some(Progress {
        ratio,
        received,
        total,
        speed: positive(&value["speed"]),
        eta: positive(&value["eta"]),
        elapsed: positive(&value["elapsed"]),
        note: None,
    })
}

pub async fn subtitle(
    runtime: &Runtime,
    spec: &TaskSpec,
    work: &Path,
    settings: &Settings,
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    let Source::Remote { url } = &spec.source else {
        return Err(AppError::new("invalidUrl"));
    };
    let language = &spec.options.subtitle.language;
    let ext = &spec.options.container;
    if !format_id(language)
        || language.contains('.')
        || !matches!(ext.as_str(), "srt" | "vtt" | "ass")
    {
        return Err(AppError::new("invalidOptions"));
    }
    let mut cmd = runtime.downloader(settings.timeout, settings.retries)?;
    cmd.current_dir(work);
    cmd.args([
        "--no-playlist",
        "--skip-download",
        "--no-overwrites",
        "--sub-langs",
        language,
        "--sub-format",
        "vtt/best",
        "--convert-subs",
        ext,
        "-o",
        "captions.%(ext)s",
    ]);
    cmd.arg(if spec.options.subtitle.automatic {
        "--write-auto-subs"
    } else {
        "--write-subs"
    });
    cmd.args(["--", media_url(url)?.as_str()]);
    processes::capture(&mut cmd, cancel, Duration::from_secs(80), 128_000).await?;
    let result = work.join(format!("captions.{language}.{ext}"));
    if !result.is_file()
        || result.metadata().map_or(true, |size| {
            size.len() == 0 || size.len() > 32 * 1024 * 1024
        })
    {
        return Err(AppError::new("noFormat"));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_requires_a_received_and_exact_total() {
        let known =
            parse_progress(r#"NGY:{"downloaded_bytes":42,"total_bytes":84,"speed":12}"#).unwrap();
        assert_eq!(known.ratio, Some(0.5));
        let unknown =
            parse_progress(r#"NGY:{"downloaded_bytes":42,"total_bytes_estimate":84}"#).unwrap();
        assert_eq!(unknown.ratio, None);
        assert_eq!(unknown.received, Some(42));
        assert!(parse_progress("debug").is_none());
    }

    #[test]
    fn metadata_tolerates_absent_fields_and_blocks_drm_formats() {
        let json = serde_json::json!({
            "title": "Кириллица",
            "formats": [
                {"format_id": "1", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 360},
                {"format_id": "2", "ext": "mp4", "vcodec": "avc1", "has_drm": true},
                {"format_id": "3", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"}
            ]
        });
        let info = parse_media(&json, "https://example.org/video").unwrap();
        assert_eq!(info.title, "Кириллица");
        assert!(info.has_audio() && info.has_video());
        assert_eq!(info.formats.len(), 2);
        assert_eq!(info.duration, None);
    }
}
