use crate::domain::{AppError, MediaInfo, Result};
use std::path::{Path, PathBuf};
use url::Url;

pub fn media_url(value: &str) -> Result<Url> {
    let value = value.trim();
    if value.len() > 8192
        || value
            .chars()
            .any(|char| char.is_control() || char.is_whitespace())
    {
        return Err(AppError::new("invalidUrl"));
    }
    let url = Url::parse(value).map_err(|_| AppError::new("invalidUrl"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(AppError::new("invalidUrl"));
    }
    Ok(url)
}

pub fn start_hint(url: &Url) -> Option<f64> {
    let hint = url
        .query_pairs()
        .find(|(key, _)| key == "t" || key == "start")
        .map(|(_, val)| val.into_owned())
        .or_else(|| url.fragment()?.strip_prefix("t=").map(ToString::to_string))?;
    parse_time(&hint).or_else(|| {
        let mut start = 0;
        let mut seconds = 0.0;
        for (i, ch) in hint.char_indices() {
            let unit = match ch {
                'h' => 3600.0,
                'm' => 60.0,
                's' => 1.0,
                _ => continue,
            };
            seconds += hint.get(start..i)?.parse::<u32>().ok()? as f64 * unit;
            start = i + 1;
        }
        (start == hint.len() && start > 0).then_some(seconds)
    })
}

pub fn parse_time(value: &str) -> Option<f64> {
    let mut parts = value.trim().rsplit(':');
    let seconds = parts.next()?.replace(',', ".");
    let (whole, fractional) = seconds.split_once('.').unwrap_or((&seconds, ""));
    if whole.is_empty()
        || !whole.bytes().all(|ch| ch.is_ascii_digit())
        || fractional.len() > 3
        || !fractional.bytes().all(|ch| ch.is_ascii_digit())
        || seconds.ends_with('.')
    {
        return None;
    }
    let seconds = seconds.parse::<f64>().ok()?;
    let Some(minutes) = parts.next() else {
        return (seconds.is_finite() && seconds < 360_000_000.0).then_some(seconds);
    };
    if seconds >= 60.0 {
        return None;
    }
    let minutes = integer(minutes)?;
    let Some(hours) = parts.next() else {
        return Some(minutes as f64 * 60.0 + seconds);
    };
    if minutes >= 60 || parts.next().is_some() {
        return None;
    }
    Some(integer(hours)? as f64 * 3600.0 + minutes as f64 * 60.0 + seconds)
}

fn integer(value: &str) -> Option<u32> {
    (value.bytes().all(|ch| ch.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

pub fn format_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"-_.".contains(&ch))
}

pub fn safe_basename(input: &str, extension: Option<&str>) -> String {
    let mut name: String = input
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    name = name.trim().trim_end_matches(['.', ' ']).to_string();
    if let Some(ext) = extension
        && let Some((head, tail)) = name.rsplit_once('.')
        && tail.eq_ignore_ascii_case(ext)
    {
        name = head.trim_end_matches(['.', ' ']).to_string();
    }
    let device = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        device.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        device.strip_prefix(prefix).is_some_and(|i| {
            matches!(
                i,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if reserved {
        name.insert(0, '_');
    }
    let mut length = 0;
    let boundary = name
        .char_indices()
        .find_map(|(i, ch)| {
            length += ch.len_utf16();
            (length > 168).then_some(i)
        })
        .unwrap_or(name.len());
    let usable = name[..boundary].trim_end_matches(['.', ' ']);
    if usable.is_empty() {
        "media".into()
    } else {
        usable.into()
    }
}

pub fn output_folder(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(AppError::new("invalidFolder"));
    }
    let resolved = path
        .canonicalize()
        .map_err(|_| AppError::new("invalidFolder"))?;
    if !resolved.is_dir() {
        return Err(AppError::new("invalidFolder"));
    }
    Ok(resolved)
}

pub fn display_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let name = path.to_string_lossy();
        if let Some(unc) = name.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(disk) = name.strip_prefix(r"\\?\")
            && disk.as_bytes().get(1) == Some(&b':')
        {
            return PathBuf::from(disk);
        }
    }
    path.to_owned()
}

pub fn local_media(path: &Path) -> Result<PathBuf> {
    const EXTENSIONS: &[&str] = &[
        "mp4", "m4v", "mkv", "mov", "avi", "webm", "ts", "mts", "m2ts", "flv", "wmv", "mpeg",
        "mpg", "ogv", "mp3", "m4a", "wav", "aiff", "aac", "flac", "opus", "ogg", "oga", "alac",
        "wma", "mka", "3gp", "vob",
    ];
    if !path.is_absolute()
        || !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
    {
        return Err(AppError::new("invalidMedia"));
    }
    let full = path
        .canonicalize()
        .map_err(|_| AppError::new("invalidMedia"))?;
    if !full.is_file() {
        return Err(AppError::new("invalidMedia"));
    }
    Ok(full)
}

pub fn render_template(template: &str, info: &MediaInfo) -> String {
    let best = info
        .formats
        .iter()
        .find(|format| format.video_codec.is_some());
    let fps = best.and_then(|item| item.fps).map(|number| {
        format!("{number:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    });
    let resolution = best
        .and_then(|item| item.height)
        .map(|height| format!("{height}p"));
    let fields = [
        ("title", Some(info.title.as_str())),
        ("author", info.author.as_deref()),
        ("date", info.date.as_deref()),
        ("platform", Some(info.platform.as_str())),
        ("id", info.id.as_deref()),
        ("fps", fps.as_deref()),
        ("resolution", resolution.as_deref()),
    ];
    let mut result = String::new();
    let mut rest = template;
    while let Some((literal, expression)) = rest.split_once('{') {
        result.push_str(literal);
        let Some((key, after)) = expression.split_once('}') else {
            rest = expression;
            break;
        };
        if let Some((_, value)) = fields.iter().find(|(name, _)| *name == key) {
            result.push_str(value.unwrap_or(""));
        }
        rest = after;
    }
    result.push_str(rest);
    if result.trim().is_empty() {
        return safe_basename(&info.title, None);
    }
    safe_basename(&result, None)
}

pub fn estimate(duration: f64, kilobits: u32) -> Option<u64> {
    (duration.is_finite() && duration > 0.0 && kilobits > 0)
        .then_some((duration * f64::from(kilobits) * 125.0).round() as u64)
}

pub fn redacted(stderr: &str) -> String {
    let mut result = String::new();
    for word in stderr.split_whitespace().take(96) {
        if !result.is_empty() {
            result.push(' ');
        }
        if word.contains("://")
            || word.contains('\\')
            || word.starts_with('/')
            || word.contains('?')
            || word.to_ascii_lowercase().contains("cookie")
            || word.to_ascii_lowercase().contains("token")
        {
            result.push_str("[…]");
        } else {
            result.extend(word.chars().filter(|ch| !ch.is_control()).take(100));
        }
        if result.len() >= 640 {
            break;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_single_windows_file_components() {
        assert_eq!(
            safe_basename("../музыка/Трек.mp3", Some("mp3")),
            ".._музыка_Трек"
        );
        assert_eq!(safe_basename("COM¹.txt", Some("txt")), "_COM¹");
        assert_eq!(safe_basename("NUL.data.mp4", Some("mp4")), "_NUL.data");
        assert_eq!(safe_basename("Кадр.  ", None), "Кадр");
        assert_eq!(safe_basename("...", None), "media");
        assert_eq!(
            safe_basename(&"🎵".repeat(200), None)
                .encode_utf16()
                .count(),
            168
        );
    }

    #[test]
    fn checks_paths() {
        assert!(output_folder(Path::new("../invalid")).is_err());
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("sound.mp3");
        assert!(local_media(&media).is_err());
        std::fs::write(&media, b"").unwrap();
        assert!(local_media(&media).is_ok());
        assert!(local_media(dir.path()).is_err());
    }

    #[test]
    fn parses_timestamp_without_losing_url_parameters() {
        let url = media_url(" https://youtu.be/example?t=1m2s&more=3 ").unwrap();
        assert_eq!(start_hint(&url), Some(62.0));
        assert!(url.query().unwrap().contains("more=3"));
        assert!(media_url("https://user:secret@example.com/a").is_err());
        assert!(media_url("file:///a").is_err());
        assert!(media_url("https://example.com/a\nb").is_err());
        assert_eq!(parse_time("01:11:52,123"), Some(4312.123));
        assert_eq!(parse_time("80:00"), Some(4800.0));
        assert_eq!(parse_time("1:61"), None);
        assert_eq!(parse_time("1.-1"), None);
    }

    #[test]
    fn estimates_and_redacts() {
        assert_eq!(estimate(60.0, 1000), Some(7_500_000));
        let result = redacted("404 https://example.com/restricted?token=secret C:\\Users\\Example");
        assert_eq!(result, "404 […] […]");
    }
}
