use crate::domain::{AppError, Capabilities, ComponentStatus, Result};
use crate::processes;
use crate::validate::display_path;
use reqwest::{Client, Response};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::{Mutex, OnceCell};
use tokio_util::sync::CancellationToken;

pub const BUNDLED_YTDLP: &str = "2026.12.06";
const YTDLP_RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";
const YTDLP_API: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";

pub struct Runtime {
    root: PathBuf,
    cache: PathBuf,
    components: PathBuf,
    override_path: RwLock<Option<PathBuf>>,
    update_lock: Mutex<()>,
    caps: OnceCell<Capabilities>,
    http: Client,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub source: &'static str,
}

impl Runtime {
    pub fn new(root: PathBuf, cache: PathBuf, components: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&cache).map_err(|_| AppError::new("storage"))?;
        std::fs::create_dir_all(&components).map_err(|_| AppError::new("storage"))?;
        let override_path = std::fs::read_to_string(components.join("active"))
            .ok()
            .as_deref()
            .map(str::trim)
            .filter(|version| version_ok(version))
            .map(|version| components.join(update_file(version)))
            .filter(|path| path.is_file());
        let http = Client::builder()
            .user_agent("nextgenY/0.1")
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .map_err(|_| AppError::new("network"))?;
        Ok(Self {
            root,
            cache,
            components,
            override_path: RwLock::new(override_path),
            update_lock: Mutex::new(()),
            caps: OnceCell::new(),
            http,
        })
    }

    pub fn cache(&self) -> &Path {
        &self.cache
    }

    pub fn available(&self) -> bool {
        ["yt-dlp", "ffmpeg", "ffprobe", "deno"]
            .iter()
            .all(|name| self.path(name).is_file())
    }

    pub fn path(&self, name: &str) -> PathBuf {
        if name == "yt-dlp"
            && let Some(path) = self
                .override_path
                .read()
                .unwrap_or_else(|error| error.into_inner())
                .as_ref()
        {
            return path.clone();
        }
        self.root
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    pub fn process(&self, name: &str) -> Result<Command> {
        let path = self.path(name);
        if !path.is_file() {
            return Err(AppError::detail("missingComponent", name));
        }
        Ok(processes::command(&display_path(&path)))
    }

    pub fn downloader(&self, timeout: u64, retries: u8) -> Result<Command> {
        let mut cmd = self.process("yt-dlp")?;
        cmd.args([
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-cache-dir",
            "--no-remote-components",
            "--no-js-runtimes",
            "--no-cookies",
            "--no-cookies-from-browser",
            "--color",
            "never",
            "--socket-timeout",
            &timeout.to_string(),
            "--retries",
            &retries.to_string(),
            "--fragment-retries",
            &retries.to_string(),
            "--extractor-retries",
            &retries.to_string(),
        ]);
        if self.path("deno").is_file() {
            let runtime = format!("deno:{}", display_path(&self.path("deno")).display());
            cmd.args(["--js-runtimes", &runtime]);
        }
        cmd.arg("--ffmpeg-location")
            .arg(display_path(&self.root))
            .env("DENO_DIR", self.cache.join("deno"));
        Ok(cmd)
    }

    pub async fn status(&self) -> Vec<ComponentStatus> {
        async fn version(
            runtime: &Runtime,
            binary: &str,
            arg: &str,
            source: &'static str,
        ) -> ComponentStatus {
            let mut version = None;
            if let Ok(mut cmd) = runtime.process(binary) {
                cmd.arg(arg);
                if let Ok(bytes) = processes::capture(
                    &mut cmd,
                    &CancellationToken::new(),
                    Duration::from_secs(12),
                    32_768,
                )
                .await
                {
                    version = String::from_utf8_lossy(&bytes).lines().next().map(|line| {
                        line.split_once(" version ")
                            .map_or(line, |(_, rest)| rest)
                            .split_whitespace()
                            .nth(usize::from(binary == "deno"))
                            .unwrap_or(line)
                            .to_owned()
                    });
                }
            }
            ComponentStatus {
                name: binary.into(),
                version,
                source,
            }
        }
        let (ytdlp, ffmpeg, ffprobe, deno) = tokio::join!(
            version(self, "yt-dlp", "--version", YTDLP_RELEASES),
            version(
                self,
                "ffmpeg",
                "-version",
                "https://www.gyan.dev/ffmpeg/builds/"
            ),
            version(
                self,
                "ffprobe",
                "-version",
                "https://www.gyan.dev/ffmpeg/builds/"
            ),
            version(
                self,
                "deno",
                "--version",
                "https://github.com/denoland/deno/releases"
            ),
        );
        vec![ytdlp, ffmpeg, ffprobe, deno]
    }

    pub async fn capabilities(&self, cancel: &CancellationToken) -> Result<Capabilities> {
        self.caps
            .get_or_try_init(|| async {
                let mut cmd = self.process("ffmpeg")?;
                cmd.args(["-hide_banner", "-encoders"]);
                let bytes =
                    processes::capture(&mut cmd, cancel, Duration::from_secs(12), 131_072).await?;
                let encoders: Vec<_> = String::from_utf8_lossy(&bytes)
                    .lines()
                    .filter_map(|line| {
                        let mut tokens = line.split_whitespace();
                        let flags = tokens.next()?;
                        if flags.len() != 6 || !matches!(flags.as_bytes()[0], b'V' | b'A' | b'S') {
                            return None;
                        }
                        let name = tokens.next()?;
                        (name != "=").then(|| name.to_owned())
                    })
                    .collect();
                let mut cmd = self.process("ffmpeg")?;
                cmd.args(["-hide_banner", "-filters"]);
                let bytes =
                    processes::capture(&mut cmd, cancel, Duration::from_secs(12), 262_144).await?;
                let filters = String::from_utf8_lossy(&bytes);
                Ok(Capabilities {
                    encoders,
                    hardware: Vec::new(),
                    frame_interpolation: filters.contains(" minterpolate "),
                    tone_mapping: filters.contains(" zscale ") && filters.contains(" tonemap "),
                    burn_subtitles: filters.contains(" subtitles "),
                })
            })
            .await
            .cloned()
    }

    pub async fn hardware(&self, cancel: &CancellationToken) -> Result<Vec<String>> {
        let caps = self.capabilities(cancel).await?;
        let mut available = Vec::new();
        for codec in ["h264", "hevc", "av1"] {
            for kind in ["nvenc", "qsv", "amf"] {
                let encoder = format!("{codec}_{kind}");
                if !caps.encoders.contains(&encoder) {
                    continue;
                }
                let mut cmd = self.process("ffmpeg")?;
                cmd.args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-nostdin",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=s=128x128:r=25",
                    "-frames:v",
                    "1",
                    "-c:v",
                    &encoder,
                    "-f",
                    "null",
                    "-",
                ]);
                if processes::capture(&mut cmd, cancel, Duration::from_secs(5), 1024)
                    .await
                    .is_ok()
                {
                    available.push(encoder);
                }
            }
        }
        Ok(available)
    }

    pub async fn get(
        &self,
        url: &str,
        max_bytes: usize,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>> {
        let transfer = async {
            let url = crate::validate::media_url(url)?;
            let response = self
                .http
                .get(url)
                .send()
                .await
                .map_err(|_| AppError::new("network"))?;
            body(response, max_bytes).await
        };
        tokio::select! {
            _ = cancel.cancelled() => Err(AppError::new("cancelled")),
            result = transfer => result,
        }
    }

    fn current_version(&self) -> String {
        self.override_path
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .and_then(|path| path.file_stem()?.to_str()?.strip_prefix("yt-dlp-"))
            .unwrap_or(BUNDLED_YTDLP)
            .to_owned()
    }

    async fn release(&self, cancel: &CancellationToken) -> Result<(String, String)> {
        let manifest = self.get(YTDLP_API, 512_000, cancel).await?;
        let release: serde_json::Value =
            serde_json::from_slice(&manifest).map_err(|_| AppError::new("update"))?;
        let version = release["tag_name"]
            .as_str()
            .filter(|tag| version_ok(tag))
            .ok_or_else(|| AppError::new("update"))?
            .to_string();
        if release["draft"].as_bool() != Some(false)
            || release["prerelease"].as_bool() != Some(false)
        {
            return Err(AppError::new("update"));
        }
        let assets = release["assets"]
            .as_array()
            .ok_or_else(|| AppError::new("update"))?;
        let name = format!("yt-dlp{}", std::env::consts::EXE_SUFFIX);
        let checksum = assets
            .iter()
            .find(|item| item["name"].as_str() == Some(&name))
            .and_then(|item| item["digest"].as_str()?.strip_prefix("sha256:"))
            .filter(|digest| {
                digest.len() == 64 && digest.bytes().all(|char| char.is_ascii_hexdigit())
            })
            .ok_or_else(|| AppError::new("update"))?
            .to_owned();
        Ok((version, checksum))
    }

    pub async fn check_update(&self, cancel: &CancellationToken) -> Result<UpdateInfo> {
        let (latest, _) = self.release(cancel).await?;
        Ok(UpdateInfo {
            current: self.current_version(),
            latest,
            source: YTDLP_RELEASES,
        })
    }

    pub async fn install_update(&self, cancel: &CancellationToken) -> Result<UpdateInfo> {
        let _update = self.update_lock.lock().await;
        let (latest, digest) = self.release(cancel).await?;
        let current = self.current_version();
        if latest <= current {
            return Ok(UpdateInfo {
                current,
                latest,
                source: YTDLP_RELEASES,
            });
        }
        let name = format!("yt-dlp{}", std::env::consts::EXE_SUFFIX);
        let url = format!("{YTDLP_RELEASES}/download/{latest}");
        let hashes = self
            .get(&format!("{url}/SHA2-256SUMS"), 16_384, cancel)
            .await?;
        let published = std::str::from_utf8(&hashes)
            .map_err(|_| AppError::new("update"))?
            .lines()
            .find_map(|line| {
                let (hash, asset) = line.split_once(char::is_whitespace)?;
                (asset.trim().trim_start_matches('*') == name).then_some(hash)
            })
            .ok_or_else(|| AppError::new("update"))?;
        if published != digest {
            return Err(AppError::new("checksum"));
        }

        let bytes = self
            .get(&format!("{url}/{name}"), 48 * 1024 * 1024, cancel)
            .await?;
        if format!("{:x}", Sha256::digest(&bytes)) != digest {
            return Err(AppError::new("checksum"));
        }
        let mut file = tempfile::Builder::new()
            .suffix(std::env::consts::EXE_SUFFIX)
            .tempfile_in(&self.components)
            .map_err(|_| AppError::new("write"))?;
        file.write_all(&bytes)
            .and_then(|_| file.as_file().sync_all())
            .map_err(|_| AppError::new("write"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(0o700))
                .map_err(|_| AppError::new("write"))?;
        }
        let temporary_path = file.into_temp_path();
        let mut version = processes::command(&temporary_path);
        version.arg("--version");
        let reported =
            processes::capture(&mut version, cancel, Duration::from_secs(20), 1024).await?;
        if String::from_utf8_lossy(&reported).trim() != latest {
            return Err(AppError::new("update"));
        }
        let path = self.components.join(update_file(&latest));
        temporary_path
            .persist(&path)
            .map_err(|_| AppError::new("write"))?;
        let mut marker = tempfile::NamedTempFile::new_in(&self.components)
            .map_err(|_| AppError::new("write"))?;
        writeln!(marker, "{latest}")
            .and_then(|_| marker.as_file().sync_all())
            .map_err(|_| AppError::new("write"))?;
        marker
            .persist(self.components.join("active"))
            .map_err(|_| AppError::new("write"))?;
        *self
            .override_path
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Some(path);
        Ok(UpdateInfo {
            current: latest.clone(),
            latest,
            source: YTDLP_RELEASES,
        })
    }

    pub async fn use_bundle(&self) -> Result<()> {
        let _update = self.update_lock.lock().await;
        match std::fs::remove_file(self.components.join("active")) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(AppError::new("write")),
        }
        *self
            .override_path
            .write()
            .unwrap_or_else(|error| error.into_inner()) = None;
        Ok(())
    }
}

fn update_file(version: &str) -> String {
    format!("yt-dlp-{version}{}", std::env::consts::EXE_SUFFIX)
}

fn version_ok(value: &str) -> bool {
    let mut parts = value.split('.');
    [4, 2, 2].iter().all(|len| {
        parts.next().is_some_and(|part| {
            part.len() == *len && part.bytes().all(|byte| byte.is_ascii_digit())
        })
    }) && parts.next().is_none()
}

async fn body(mut response: Response, limit: usize) -> Result<Vec<u8>> {
    if !response.status().is_success() {
        return Err(AppError::detail(
            match response.status().as_u16() {
                403 | 451 => "access",
                404 | 410 => "unavailable",
                _ => "network",
            },
            format!("HTTP {}", response.status().as_u16()),
        ));
    }
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err(AppError::new("outputLimit"));
    }
    let mut result = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| AppError::new("network"))?
    {
        if result.len() + chunk.len() > limit {
            return Err(AppError::new("outputLimit"));
        }
        result.extend_from_slice(&chunk);
    }
    Ok(result)
}
