use crate::domain::{
    AppError, MediaInfo, Mode, Options, Output, Progress, Result, Settings, Source, Stage, TaskSpec,
};
use crate::downloader;
use crate::multimedia::{self, ImagePlan, Processing};
use crate::runtime::Runtime;
use crate::validate::{display_path, estimate, local_media, output_folder, safe_basename};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub async fn prepare(
    runtime: &Runtime,
    info: &MediaInfo,
    mut options: Options,
    cancel: &CancellationToken,
) -> Result<TaskSpec> {
    let source = match (&info.track_url, &info.track_audio) {
        (Some(_), Some(audio)) if !info.track_preview_only && options.mode.audio() => {
            Source::Remote {
                url: audio.url.clone(),
            }
        }
        (Some(_), _) => return Err(AppError::new("trackAudioUnavailable")),
        _ => info.source.clone(),
    };
    if info.live && !matches!(options.mode, Mode::Thumbnail | Mode::Subtitle) {
        return Err(AppError::new("live"));
    }
    let folder = output_folder(&options.folder)?;
    tempfile::NamedTempFile::new_in(&folder).map_err(|_| AppError::new("write"))?;
    options.folder = display_path(&folder);

    let (selection, source_video, source_audio) = multimedia::choose_source(info, &options)?;
    let thumbnail = info.thumbnails.get(options.image.index).cloned();
    if options.mode == Mode::Thumbnail && thumbnail.is_none() {
        return Err(AppError::new("noImage"));
    }
    if options.audio.cover && thumbnail.is_none() {
        return Err(AppError::new("noImage"));
    }
    if (options.mode == Mode::Subtitle || options.subtitle.application.is_some())
        && !info.subtitles.iter().any(|subtitle| {
            subtitle.language == options.subtitle.language
                && subtitle.automatic == options.subtitle.automatic
        })
    {
        return Err(AppError::new("noFormat"));
    }
    let ext = multimedia::effective_extension(&options, source_audio.as_deref()).to_owned();
    if options.name.trim().is_empty() {
        options.name = info.title.clone();
    }
    options.name = safe_basename(&options.name, Some(&ext));
    let duration = options.trim.map(|range| range.length()).or(info.duration);
    let rate = options.video.bitrate.unwrap_or(0) + options.audio.bitrate.unwrap_or(0);
    let estimated = options
        .video
        .max_size_mib
        .map(|mib| (mib * 1_048_576.0) as u64)
        .or_else(|| duration.and_then(|duration| estimate(duration, rate)));
    if options.mode.video() || options.mode.audio() {
        check_space(&folder, estimated.unwrap_or(4 * 1024 * 1024))?;
    }
    let spec = TaskSpec {
        source,
        title: info.title.clone(),
        platform: info.platform.clone(),
        duration: info.duration,
        thumbnail,
        selection,
        source_audio,
        source_video,
        has_audio: info.has_audio(),
        options,
    };
    multimedia::validate_options(&spec, &runtime.capabilities(cancel).await?)?;
    Ok(spec)
}

fn check_space(path: &Path, needed: u64) -> Result<()> {
    if let Ok(space) = fs2::available_space(path)
        && space < needed
    {
        return Err(AppError::new("space"));
    }
    Ok(())
}

pub async fn fetch(
    runtime: &Runtime,
    spec: &TaskSpec,
    work: &Path,
    settings: &Settings,
    cancel: &CancellationToken,
    mut report: impl FnMut(Stage, Progress) + Send,
) -> Result<Inputs> {
    if cancel.is_cancelled() {
        return Err(AppError::new("cancelled"));
    }
    if let Source::Remote { url } = &spec.source
        && crate::validate::media_url(url).is_ok_and(|url| crate::music::is_catalog(&url))
    {
        return Err(AppError::new("trackAudioUnavailable"));
    }
    check_space(runtime.cache(), 4 * 1024 * 1024)?;
    let mut cover = None;
    let mut trim = spec.options.trim;
    if spec.options.mode == Mode::Subtitle {
        report(Stage::Downloading, Progress::default());
        let path = downloader::subtitle(runtime, spec, work, settings, cancel).await?;
        return Ok(Inputs {
            media: path,
            cover,
            captions: None,
            trim,
        });
    }
    if (spec.options.mode == Mode::Thumbnail || spec.options.audio.cover)
        && let Some(image) = &spec.thumbnail
    {
        report(Stage::Downloading, Progress::default());
        cover = Some(multimedia::get_image(runtime, &image.url, work, cancel).await?);
        if spec.options.mode == Mode::Thumbnail {
            return Ok(Inputs {
                media: cover.ok_or_else(|| AppError::new("noImage"))?,
                cover: None,
                captions: None,
                trim,
            });
        }
    }
    let media = match &spec.source {
        Source::Local { path } => local_media(path)?,
        Source::Remote { .. } => {
            let section = trim.filter(|trim| {
                trim.fast
                    && trim.partial
                    && (trim.start > 0.001
                        || spec
                            .duration
                            .is_some_and(|length| trim.end + 0.001 < length))
            });
            let mut section_done = None;
            if let Some(range) = section {
                let partial = work.join("range");
                tokio::fs::create_dir_all(&partial)
                    .await
                    .map_err(|_| AppError::new("write"))?;
                report(
                    Stage::Downloading,
                    Progress {
                        note: Some("range".into()),
                        ..Progress::default()
                    },
                );
                match downloader::fetch(
                    runtime,
                    spec,
                    &partial,
                    settings,
                    cancel,
                    Some(range),
                    &mut report,
                )
                .await
                {
                    Ok(path) => {
                        if let Ok(probe) = multimedia::inspect(runtime, &path, cancel).await
                            && probe.output.duration.is_some_and(|duration| {
                                duration >= range.length() * 0.75
                                    && duration <= range.length() + 8.0
                            })
                        {
                            section_done = Some(path);
                            trim = Some(crate::domain::Trim {
                                start: 0.0,
                                end: range.length(),
                                ..range
                            });
                        }
                    }
                    Err(error) if error.code == "cancelled" => return Err(error),
                    Err(_) => {}
                }
            }
            if let Some(part) = section_done {
                part
            } else {
                let note = trim.map(|_| "fullSource".into());
                report(
                    Stage::Downloading,
                    Progress {
                        note: note.clone(),
                        ..Progress::default()
                    },
                );
                downloader::fetch(
                    runtime,
                    spec,
                    work,
                    settings,
                    cancel,
                    None,
                    |stage, mut update| {
                        update.note.clone_from(&note);
                        report(stage, update);
                    },
                )
                .await?
            }
        }
    };
    let captions = if spec.options.subtitle.application.is_some() {
        let mut subtitle = spec.clone();
        subtitle.options.container = "srt".into();
        report(Stage::Downloading, Progress::default());
        Some(downloader::subtitle(runtime, &subtitle, work, settings, cancel).await?)
    } else {
        None
    };
    Ok(Inputs {
        media,
        cover,
        captions,
        trim,
    })
}

pub struct Inputs {
    pub media: PathBuf,
    pub cover: Option<PathBuf>,
    pub captions: Option<PathBuf>,
    pub trim: Option<crate::domain::Trim>,
}

pub async fn convert(
    runtime: &Runtime,
    spec: &TaskSpec,
    work: &Path,
    inputs: &Inputs,
    settings: &Settings,
    cancel: &CancellationToken,
    mut report: impl FnMut(Stage, Progress) + Send,
) -> Result<Output> {
    let stage = multimedia::processing_stage(&spec.options);
    report(stage, Progress::default());
    let result = match spec.options.mode {
        Mode::Subtitle => {
            let metadata = tokio::fs::metadata(&inputs.media)
                .await
                .map_err(|_| AppError::new("verify"))?;
            Output {
                path: inputs.media.clone(),
                bytes: metadata.len(),
                extension: spec.options.container.clone(),
                ..Output::default()
            }
        }
        Mode::Thumbnail | Mode::Frame => {
            let image = &spec.options.image;
            if spec.options.container == "source" {
                multimedia::inspect(runtime, &inputs.media, cancel)
                    .await?
                    .output
            } else {
                let path = work.join(format!("result.{}", spec.options.container));
                multimedia::write_image(
                    runtime,
                    &inputs.media,
                    &path,
                    ImagePlan {
                        time: if spec.options.mode == Mode::Frame {
                            Some(image.time.unwrap_or(0.0))
                        } else {
                            None
                        },
                        width: image.width,
                        height: image.height,
                        quality: image.quality,
                    },
                    cancel,
                )
                .await?;
                multimedia::inspect(runtime, &path, cancel).await?.output
            }
        }
        _ => {
            let before = multimedia::inspect(runtime, &inputs.media, cancel).await?;
            let cover = if let Some(cover) = inputs.cover.as_ref() {
                let dest = work.join("embedded-cover.jpg");
                multimedia::write_image(
                    runtime,
                    cover,
                    &dest,
                    ImagePlan {
                        time: None,
                        width: Some(1000),
                        height: Some(1000),
                        quality: Some(88),
                    },
                    cancel,
                )
                .await?;
                Some(dest)
            } else {
                None
            };
            let ext = multimedia::effective_extension(
                &spec.options,
                before.output.audio_codec.as_deref(),
            );
            let dest = work.join(format!("result.{ext}"));
            let mut processing = spec.clone();
            let maximum = spec
                .options
                .video
                .max_size_mib
                .map(|mib| (mib * 1_048_576.0) as u64);
            if let Some(maximum) = maximum {
                let duration = inputs
                    .trim
                    .map(|trim| trim.length())
                    .or(before.output.duration)
                    .ok_or_else(|| AppError::new("sizeLimit"))?;
                let audio = if let Some(source) = before.output.audio_codec.as_deref() {
                    let codec = spec.options.audio.codec.as_deref().unwrap_or(source);
                    if !matches!(codec, "aac" | "mp3" | "opus" | "vorbis" | "ac3" | "mp2") {
                        return Err(AppError::new("sizeAudio"));
                    }
                    processing.options.audio.bitrate =
                        Some(spec.options.audio.bitrate.unwrap_or(96));
                    processing.options.audio.bitrate.unwrap_or(0)
                } else {
                    0
                };
                processing.options.video.bitrate = Some(size_bitrate(maximum, duration, audio)?);
                processing.options.video.rate_control = Some("vbr".into());
                processing.options.video.quality = None;
            }
            let output = multimedia::process(
                runtime,
                Processing {
                    path: &inputs.media,
                    inspection: &before,
                    cover: cover.as_deref(),
                    captions: inputs.captions.as_deref(),
                    destination: &dest,
                    spec: &processing,
                    trim: inputs.trim,
                },
                settings,
                cancel,
                |progress| report(stage, progress),
            )
            .await?;
            if maximum.is_some_and(|limit| output.bytes > limit) {
                return Err(AppError::new("sizeLimit"));
            }
            output
        }
    };
    if result.bytes == 0 {
        return Err(AppError::new("verify"));
    }
    Ok(result)
}

fn size_bitrate(maximum: u64, seconds: f64, audio: u32) -> Result<u32> {
    let total = (maximum as f64 * 0.88 / (seconds * 125.0)).floor() as u32;
    let video = total.saturating_sub(audio);
    if video < 64 {
        return Err(AppError::new("sizeLimit"));
    }
    Ok(video.min(200_000))
}

pub async fn publish(
    mut output: Output,
    spec: &TaskSpec,
    cancel: &CancellationToken,
) -> Result<Output> {
    use std::io::ErrorKind;
    use tokio::io::AsyncWriteExt;

    let folder = output_folder(&spec.options.folder)?;
    check_space(&folder, output.bytes)?;
    let file = tempfile::Builder::new()
        .prefix(".nextgenY-")
        .suffix(".part")
        .tempfile_in(&folder)
        .map_err(|_| AppError::new("write"))?;
    let (file, temporary_path) = file.into_parts();
    let mut file = tokio::fs::File::from_std(file);
    let mut source = tokio::fs::File::open(&output.path)
        .await
        .map_err(|_| AppError::new("invalidMedia"))?;
    let copied = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(AppError::new("cancelled")),
        result = tokio::io::copy(&mut source, &mut file) => result.map_err(|error| {
            AppError::new(if error.kind() == ErrorKind::StorageFull { "space" } else { "write" })
        })?,
    };
    if copied != output.bytes {
        return Err(AppError::new("verify"));
    }
    file.flush().await.map_err(|_| AppError::new("write"))?;
    file.sync_all().await.map_err(|_| AppError::new("write"))?;
    drop(file);
    if cancel.is_cancelled() {
        return Err(AppError::new("cancelled"));
    }

    let mut path = folder.join(multimedia::output_name(
        &spec.options.name,
        &output.extension,
    ));
    let mut temporary_path = temporary_path;
    if spec.options.conflict == crate::domain::Conflict::Replace {
        if let Source::Local { path: input } = &spec.source
            && path.canonicalize().ok().as_ref() == input.canonicalize().ok().as_ref()
        {
            return Err(AppError::new("sameFile"));
        }
        temporary_path
            .persist(&path)
            .map_err(|_| AppError::new("write"))?;
    } else {
        let base = safe_basename(&spec.options.name, Some(&output.extension));
        for number in 1..=10_000 {
            match temporary_path.persist_noclobber(&path) {
                Ok(()) => {
                    output.path = display_path(&path);
                    return Ok(output);
                }
                Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
                    if spec.options.conflict == crate::domain::Conflict::Refuse {
                        return Err(AppError::new("exists"));
                    }
                    temporary_path = error.path;
                    let ext = &output.extension;
                    path = folder.join(format!("{base} ({}).{ext}", number + 1));
                }
                Err(_) => return Err(AppError::new("write")),
            }
        }
        return Err(AppError::new("exists"));
    }
    output.path = display_path(&path);
    Ok(output)
}
