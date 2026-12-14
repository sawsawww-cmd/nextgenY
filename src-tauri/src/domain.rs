use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AppError {
    pub fn new(code: &str) -> Self {
        Self {
            code: code.into(),
            detail: None,
        }
    }

    pub fn detail(code: &str, detail: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            detail: Some(detail.into()),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code)?;
        if let Some(detail) = &self.detail {
            write!(f, " ({detail})")?;
        }
        Ok(())
    }
}

impl std::error::Error for AppError {}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, Hash, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Source {
    Remote { url: String },
    Local { path: PathBuf },
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormat {
    pub id: String,
    pub ext: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub bitrate: Option<f64>,
    pub audio_bitrate: Option<f64>,
    pub bytes: Option<u64>,
    pub estimated: bool,
    pub language: Option<String>,
    pub dynamic_range: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Thumbnail {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subtitle {
    pub language: String,
    pub name: Option<String>,
    pub automatic: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackAudio {
    pub url: String,
    pub platform: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Clone, Debug, Default)]
pub struct TrackDetails {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub key: String,
    pub source: Source,
    pub id: Option<String>,
    pub title: String,
    pub author: Option<String>,
    pub date: Option<String>,
    pub duration: Option<f64>,
    pub start_hint: Option<f64>,
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_url: Option<String>,
    #[serde(default)]
    pub track_preview_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_audio: Option<TrackAudio>,
    #[serde(skip)]
    pub track_details: Option<TrackDetails>,
    pub formats: Vec<MediaFormat>,
    pub thumbnails: Vec<Thumbnail>,
    pub subtitles: Vec<Subtitle>,
    pub live: bool,
}

impl MediaInfo {
    pub fn has_video(&self) -> bool {
        self.formats.iter().any(|item| item.video_codec.is_some())
    }

    pub fn has_audio(&self) -> bool {
        self.formats.iter().any(|item| item.audio_codec.is_some())
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistItem {
    pub title: String,
    pub url: String,
    pub duration: Option<f64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Video,
    Audio,
    Thumbnail,
    ClipVideo,
    ClipAudio,
    Frame,
    Subtitle,
}

impl Mode {
    pub fn video(self) -> bool {
        matches!(self, Self::Video | Self::ClipVideo)
    }

    pub fn audio(self) -> bool {
        matches!(self, Self::Audio | Self::ClipAudio)
    }

    pub fn image(self) -> bool {
        matches!(self, Self::Thumbnail | Self::Frame)
    }

    pub fn clip(self) -> bool {
        matches!(self, Self::ClipVideo | Self::ClipAudio)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Conflict {
    #[default]
    Number,
    Refuse,
    Replace,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trim {
    pub start: f64,
    pub end: f64,
    pub fast: bool,
    pub partial: bool,
}

impl Trim {
    pub fn length(self) -> f64 {
        self.end - self.start
    }

    pub fn validate(self, duration: Option<f64>) -> Result<()> {
        if !self.start.is_finite()
            || !self.end.is_finite()
            || self.start < 0.0
            || self.length() < 0.001
            || duration.is_some_and(|length| self.end > length + 0.001)
        {
            return Err(AppError::new("invalidRange"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VideoOptions {
    pub format_id: Option<String>,
    pub codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub interpolate: bool,
    pub bitrate: Option<u32>,
    pub max_size_mib: Option<f64>,
    pub rate_control: Option<String>,
    pub quality: Option<u8>,
    pub speed: Option<String>,
    pub hardware: Option<String>,
    pub tone_map: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AudioOptions {
    pub format_id: Option<String>,
    pub codec: Option<String>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub normalize: bool,
    pub tags: Tags,
    pub cover: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub date: Option<String>,
    pub genre: Option<String>,
    pub track: Option<String>,
    pub comment: Option<String>,
}

impl Tags {
    pub fn entries(&self) -> [(&'static str, &Option<String>); 7] {
        [
            ("title", &self.title),
            ("artist", &self.artist),
            ("album", &self.album),
            ("date", &self.date),
            ("genre", &self.genre),
            ("track", &self.track),
            ("comment", &self.comment),
        ]
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImageOptions {
    pub index: usize,
    pub quality: Option<u8>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub time: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SubtitleOptions {
    pub language: String,
    pub automatic: bool,
    pub application: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub mode: Mode,
    pub container: String,
    pub name: String,
    pub folder: PathBuf,
    #[serde(default)]
    pub conflict: Conflict,
    #[serde(default)]
    pub video: VideoOptions,
    #[serde(default)]
    pub audio: AudioOptions,
    #[serde(default)]
    pub image: ImageOptions,
    #[serde(default)]
    pub subtitle: SubtitleOptions,
    #[serde(default)]
    pub trim: Option<Trim>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSpec {
    pub source: Source,
    pub title: String,
    pub platform: String,
    pub duration: Option<f64>,
    pub thumbnail: Option<Thumbnail>,
    pub selection: Option<String>,
    pub source_audio: Option<String>,
    pub source_video: Option<String>,
    pub has_audio: bool,
    pub options: Options,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Queued,
    Preparing,
    Downloading,
    Pausing,
    Paused,
    Merging,
    Converting,
    Trimming,
    WritingMetadata,
    Finalizing,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl Stage {
    pub fn active(self) -> bool {
        matches!(
            self,
            Self::Preparing
                | Self::Downloading
                | Self::Pausing
                | Self::Merging
                | Self::Converting
                | Self::Trimming
                | Self::WritingMetadata
                | Self::Finalizing
        )
    }

    pub fn removable(self) -> bool {
        !self.active() && self != Self::Queued
    }

    pub fn retryable(self) -> bool {
        matches!(
            self,
            Self::Failed | Self::Cancelled | Self::Interrupted | Self::Paused | Self::Completed
        )
    }

    pub fn can_transition(self, to: Self) -> bool {
        if self == to {
            return true;
        }
        match self {
            Self::Queued => matches!(to, Self::Preparing | Self::Cancelled | Self::Interrupted),
            Self::Preparing => matches!(
                to,
                Self::Downloading
                    | Self::Trimming
                    | Self::Converting
                    | Self::Finalizing
                    | Self::WritingMetadata
                    | Self::Pausing
                    | Self::Cancelled
                    | Self::Failed
                    | Self::Interrupted
            ),
            Self::Downloading | Self::Merging => matches!(
                to,
                Self::Downloading
                    | Self::Merging
                    | Self::Converting
                    | Self::WritingMetadata
                    | Self::Trimming
                    | Self::Finalizing
                    | Self::Pausing
                    | Self::Cancelled
                    | Self::Failed
                    | Self::Interrupted
            ),
            Self::Pausing => matches!(
                to,
                Self::Paused | Self::Cancelled | Self::Interrupted | Self::Completed
            ),
            Self::Converting | Self::Trimming | Self::WritingMetadata => matches!(
                to,
                Self::Finalizing
                    | Self::WritingMetadata
                    | Self::Cancelled
                    | Self::Failed
                    | Self::Interrupted
            ),
            Self::Finalizing => matches!(
                to,
                Self::Completed | Self::Cancelled | Self::Failed | Self::Interrupted
            ),
            other if other.retryable() => matches!(to, Self::Queued | Self::Cancelled),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub ratio: Option<f64>,
    pub received: Option<u64>,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<f64>,
    pub elapsed: Option<f64>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub path: PathBuf,
    pub extension: String,
    pub bytes: u64,
    pub duration: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub bitrate: Option<u64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub pixel_format: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub created: u64,
    pub updated: u64,
    pub order: i64,
    pub stage: Stage,
    pub spec: TaskSpec,
    pub progress: Progress,
    pub output: Option<Output>,
    pub error: Option<AppError>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: String,
    pub theme: String,
    pub animations: bool,
    pub auto_analyze: bool,
    pub monitor_clipboard: bool,
    pub history: bool,
    pub notifications: bool,
    pub tray: bool,
    pub folder: PathBuf,
    pub audio_folder: Option<PathBuf>,
    pub video_folder: Option<PathBuf>,
    pub remember_options: bool,
    pub downloads: usize,
    pub encodes: usize,
    pub retries: u8,
    pub timeout: u64,
    pub rate_limit: Option<u64>,
    pub threads: u8,
    pub resume: bool,
    pub filename_template: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "ru".into(),
            theme: "dark".into(),
            animations: true,
            auto_analyze: true,
            monitor_clipboard: false,
            history: true,
            notifications: true,
            tray: false,
            folder: PathBuf::new(),
            audio_folder: None,
            video_folder: None,
            remember_options: true,
            downloads: 2,
            encodes: 1,
            retries: 2,
            timeout: 20,
            rate_limit: None,
            threads: 2,
            resume: true,
            filename_template: "{title}".into(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !matches!(self.language.as_str(), "ru" | "en")
            || !matches!(self.theme.as_str(), "system" | "dark" | "light")
            || !(1..=8).contains(&self.downloads)
            || !(1..=4).contains(&self.encodes)
            || !(1..=32).contains(&self.threads)
            || self.retries > 8
            || !(5..=120).contains(&self.timeout)
            || self
                .rate_limit
                .is_some_and(|rate| !(1024..=1_073_741_824).contains(&rate))
            || self.filename_template.len() > 300
        {
            return Err(AppError::new("invalidOptions"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub name: String,
    pub mode: Mode,
    pub container: String,
    pub video: VideoOptions,
    pub audio: AudioOptions,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentStatus {
    pub name: String,
    pub version: Option<String>,
    pub source: &'static str,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub encoders: Vec<String>,
    pub hardware: Vec<String>,
    pub frame_interpolation: bool,
    pub tone_mapping: bool,
    pub burn_subtitles: bool,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_fragment_and_task_transitions() {
        let range = Trim {
            start: 1.25,
            end: 3.75,
            fast: false,
            partial: false,
        };
        assert!(range.validate(Some(4.0)).is_ok());
        assert_eq!(range.length(), 2.5);
        assert!(range.validate(Some(2.0)).is_err());
        assert!(
            Trim {
                start: -1.0,
                ..range
            }
            .validate(None)
            .is_err()
        );
        assert!(
            Trim {
                end: f64::NAN,
                ..range
            }
            .validate(None)
            .is_err()
        );
        assert!(Stage::Queued.can_transition(Stage::Preparing));
        assert!(Stage::Downloading.can_transition(Stage::Pausing));
        assert!(!Stage::Completed.can_transition(Stage::Downloading));
    }
}
