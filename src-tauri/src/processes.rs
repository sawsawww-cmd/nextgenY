use crate::domain::{AppError, Result};
use crate::validate::redacted;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio_util::sync::CancellationToken;

pub fn command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .env("PYTHONIOENCODING", "utf-8")
        .env("DENO_NO_UPDATE_CHECK", "1")
        .env("NO_COLOR", "1");
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    #[cfg(unix)]
    command.process_group(0);
    command
}

pub async fn capture(
    command: &mut Command,
    cancel: &CancellationToken,
    duration: Duration,
    limit: usize,
) -> Result<Vec<u8>> {
    run(command, cancel, duration, limit, None).await
}

pub async fn stream(
    command: &mut Command,
    cancel: &CancellationToken,
    duration: Duration,
    mut callback: impl FnMut(&str) + Send,
) -> Result<()> {
    run(command, cancel, duration, 0, Some(&mut callback)).await?;
    Ok(())
}

async fn run(
    command: &mut Command,
    cancel: &CancellationToken,
    duration: Duration,
    limit: usize,
    callback: Option<&mut (dyn FnMut(&str) + Send)>,
) -> Result<Vec<u8>> {
    if cancel.is_cancelled() {
        return Err(AppError::new("cancelled"));
    }
    let mut child = command
        .spawn()
        .map_err(|error| AppError::detail("component", format!("{:?}", error.kind())))?;
    let group = match ProcessGroup::attach(&child) {
        Ok(group) => group,
        Err(error) => {
            let _ = child.kill().await;
            return Err(error);
        }
    };
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::new("component"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::new("component"))?;

    let child_result = async {
        let result = async {
            child
                .wait()
                .await
                .map_err(|error| AppError::detail("component", format!("{:?}", error.kind())))
        };
        let (status, stdout, stderr) =
            tokio::try_join!(result, output(stdout, limit, callback), error_tail(stderr))?;
        if !status.success() {
            let lines = String::from_utf8_lossy(&stderr);
            let detail = if lines.trim().is_empty() {
                status.to_string()
            } else {
                redacted(lines.trim())
            };
            return Err(AppError::detail(classify(&lines), detail));
        }
        Ok(stdout)
    };
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(AppError::new("cancelled")),
        _ = tokio::time::sleep(duration) => Err(AppError::new("timeout")),
        result = child_result => result,
    };
    drop(group);
    if result.is_err() {
        let _ = child.kill().await;
    }
    result
}

async fn output(
    input: impl AsyncRead + Unpin,
    limit: usize,
    mut callback: Option<&mut (dyn FnMut(&str) + Send)>,
) -> Result<Vec<u8>> {
    if let Some(callback) = callback.as_mut() {
        let mut reader = BufReader::new(input);
        let mut line = Vec::new();
        loop {
            let count = (&mut reader)
                .take(65_537)
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| AppError::new("component"))?;
            if count == 0 {
                break;
            }
            if count == 65_537 {
                return Err(AppError::new("outputLimit"));
            }
            if let Ok(line) = std::str::from_utf8(&line) {
                callback(line.trim_end());
            }
            line.clear();
        }
        return Ok(Vec::new());
    }
    let mut bytes = Vec::new();
    input
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|_| AppError::new("component"))?;
    if bytes.len() > limit {
        return Err(AppError::new("outputLimit"));
    }
    Ok(bytes)
}

async fn error_tail(mut input: impl AsyncRead + Unpin) -> Result<Vec<u8>> {
    const LIMIT: usize = 8192;
    let mut buffer = [0_u8; 2048];
    let mut tail = Vec::with_capacity(LIMIT);
    loop {
        let read = input
            .read(&mut buffer)
            .await
            .map_err(|_| AppError::new("component"))?;
        if read == 0 {
            return Ok(tail);
        }
        let remove = (tail.len() + read).saturating_sub(LIMIT);
        tail.drain(..remove);
        tail.extend_from_slice(&buffer[..read]);
    }
}

pub fn classify(stderr: &str) -> &'static str {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("unsupported url") || lower.contains("no suitable extractor") {
        "unsupported"
    } else if [
        "403",
        "451",
        "sign in",
        "logged-in",
        "login required",
        "private video",
        "drm",
        "not available in your country",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        "access"
    } else if ["404", "video unavailable", "removed", "unavailable"]
        .iter()
        .any(|word| lower.contains(word))
    {
        "unavailable"
    } else if [
        "failed to resolve",
        "connection refused",
        "unable to connect",
        "certificate verify",
        "network is unreachable",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        "network"
    } else if lower.contains("no space left") || lower.contains("not enough space") {
        "space"
    } else if lower.contains("permission denied") || lower.contains("access is denied") {
        "write"
    } else if lower.contains("requested format is not available")
        || lower.contains("no video formats found")
    {
        "noFormat"
    } else if lower.contains("unknown encoder")
        || lower.contains("error initializing output stream")
        || lower.contains("cannot load")
    {
        "encoder"
    } else if lower.contains("timed out") {
        "timeout"
    } else if lower.contains("invalid data found") || lower.contains("moov atom not found") {
        "invalidMedia"
    } else {
        "engine"
    }
}

struct ProcessGroup {
    #[cfg(windows)]
    job: usize,
    #[cfg(unix)]
    pgid: i32,
}

impl ProcessGroup {
    fn attach(child: &Child) -> Result<Self> {
        #[cfg(windows)]
        {
            use std::{mem::size_of, ptr};
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                SetInformationJobObject,
            };

            let process = child
                .raw_handle()
                .ok_or_else(|| AppError::new("component"))?;
            unsafe {
                let job = CreateJobObjectW(ptr::null(), ptr::null());
                if job.is_null() {
                    return Err(AppError::detail("component", "CreateJobObjectW"));
                }
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    ptr::from_ref(&info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                    || AssignProcessToJobObject(job, process.cast()) == 0
                {
                    let error = std::io::Error::last_os_error();
                    CloseHandle(job);
                    return Err(AppError::detail(
                        "component",
                        format!("Job Object {}", error.raw_os_error().unwrap_or(0)),
                    ));
                }
                Ok(Self { job: job as usize })
            }
        }
        #[cfg(unix)]
        {
            let pid = child.id().ok_or_else(|| AppError::new("component"))?;
            Ok(Self { pgid: pid as i32 })
        }
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.job as _);
        }
        #[cfg(unix)]
        unsafe {
            libc::kill(-self.pgid, libc::SIGKILL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_engine_errors() {
        assert_eq!(classify("ERROR: HTTP Error 403: Forbidden"), "access");
        assert_eq!(classify("ERROR: Unsupported URL"), "unsupported");
        assert_eq!(classify("No space left on device"), "space");
        assert_eq!(
            classify("ERROR: Requested format is not available"),
            "noFormat"
        );
    }
}
