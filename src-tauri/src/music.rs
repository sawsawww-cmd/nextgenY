use crate::domain::{AppError, MediaInfo, Result, Source, TrackAudio, TrackDetails as Details};
use crate::{downloader, processes, runtime::Runtime, validate::media_url};
use reqwest::{Client, header, redirect};
use scraper::{Html, Selector};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use unicode_normalization::UnicodeNormalization;
use url::Url;

const HTML_LIMIT: usize = 1024 * 1024;
const OEMBED_LIMIT: usize = 64 * 1024;
const MATCH_TIMEOUT: Duration = Duration::from_secs(55);

#[derive(Clone, Copy, PartialEq)]
enum Provider {
    Spotify,
    Yandex,
    Lane,
}

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::Yandex => "Yandex Music",
            Self::Lane => "Lane",
        }
    }
}

pub struct TrackLink {
    provider: Provider,
    url: Url,
}

#[derive(Deserialize)]
struct SpotifyEmbed {
    provider_name: String,
    title: String,
    html: String,
}

fn provider(host: &str) -> Option<Provider> {
    match host {
        "open.spotify.com" | "spotify.link" => Some(Provider::Spotify),
        "music.yandex.ru" | "music.yandex.by" | "music.yandex.kz" | "music.yandex.com" => {
            Some(Provider::Yandex)
        }
        "share.sk-lane.com" => Some(Provider::Lane),
        _ => None,
    }
}

pub fn is_catalog(url: &Url) -> bool {
    url.host_str().and_then(provider).is_some()
}

fn spotify_id(value: &str) -> bool {
    value.len() == 22 && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn yandex_id(value: &str) -> bool {
    (1..=20).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn track_path(url: &Url) -> Option<String> {
    let parts: Vec<_> = url
        .path()
        .trim_end_matches('/')
        .split('/')
        .skip(1)
        .collect();
    match (url.host_str()?, parts.as_slice()) {
        ("open.spotify.com", ["track", id]) if spotify_id(id) => Some(format!("/track/{id}")),
        ("open.spotify.com", [locale, "track", id])
            if locale.strip_prefix("intl-").is_some_and(|code| {
                (2..=8).contains(&code.len())
                    && code
                        .bytes()
                        .all(|byte| byte.is_ascii_alphabetic() || byte == b'-')
            }) && spotify_id(id) =>
        {
            Some(format!("/track/{id}"))
        }
        ("spotify.link", [code])
            if (1..=128).contains(&code.len())
                && code.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
        {
            Some(format!("/{code}"))
        }
        ("share.sk-lane.com", ["share", code])
            if (1..=128).contains(&code.len())
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) =>
        {
            Some(format!("/share/{code}"))
        }
        (host, ["track", id]) if provider(host) == Some(Provider::Yandex) && yandex_id(id) => {
            Some(format!("/track/{id}"))
        }
        (host, ["album", album, "track", id] | ["iframe", "album", album, "track", id])
            if provider(host) == Some(Provider::Yandex) && yandex_id(album) && yandex_id(id) =>
        {
            Some(format!("/album/{album}/track/{id}"))
        }
        (host, ["iframe"]) if provider(host) == Some(Provider::Yandex) => {
            let mut parts = url.fragment()?.split('/');
            match (parts.next(), parts.next(), parts.next(), parts.next()) {
                (Some("track"), Some(id), Some(album), None)
                    if yandex_id(album) && yandex_id(id) =>
                {
                    Some(format!("/album/{album}/track/{id}"))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

impl TrackLink {
    pub fn parse(url: &Url) -> Result<Option<Self>> {
        let Some(provider) = url.host_str().and_then(provider) else {
            return Ok(None);
        };
        let path = track_path(url)
            .filter(|_| url.port().is_none())
            .ok_or_else(|| AppError::new("trackLink"))?;
        let url = Url::parse(&format!("https://{}{path}", url.host_str().unwrap()))
            .map_err(|_| AppError::new("trackLink"))?;
        Ok(Some(Self { provider, url }))
    }

    pub async fn analyze(
        &self,
        source: Source,
        runtime: &Runtime,
        cancel: &CancellationToken,
    ) -> Result<MediaInfo> {
        let client = Client::builder()
            .https_only(true)
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .user_agent(concat!("nextgenY/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| AppError::new("trackLookup"))?;
        let (url, details) = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(AppError::new("cancelled")),
            result = self.lookup(&client) => result?,
        };
        let mut info = MediaInfo {
            key: uuid::Uuid::new_v4().to_string(),
            source,
            id: None,
            title: details.title.clone().unwrap_or_default(),
            author: details.artist.clone(),
            date: None,
            duration: details.duration,
            start_hint: None,
            platform: self.provider.name().into(),
            track_url: Some(url.to_string()),
            track_audio: None,
            track_details: Some(details.clone()),
            formats: vec![],
            thumbnails: vec![],
            subtitles: vec![],
            live: false,
        };
        if let Some((audio, media)) = find_audio(runtime, &details, None, 1, cancel).await.pop() {
            set_audio(&mut info, audio, media);
        }
        if cancel.is_cancelled() {
            return Err(AppError::new("cancelled"));
        }
        Ok(info)
    }

    async fn lookup(&self, client: &Client) -> Result<(Url, Details)> {
        if self.provider == Provider::Spotify {
            return spotify_lookup(client, &self.url).await;
        }
        let details = match read(client, self.url.clone(), "text/html", HTML_LIMIT).await {
            Some(body) => {
                let html = String::from_utf8_lossy(&body);
                match self.provider {
                    Provider::Yandex => yandex_details(&html, &self.url),
                    Provider::Lane => lane_lookup(client, &html, &self.url).await,
                    Provider::Spotify => None,
                }
            }
            None => None,
        };
        Ok((self.url.clone(), details.unwrap_or_default()))
    }
}

pub async fn alternatives(
    original: &MediaInfo,
    runtime: &Runtime,
    cancel: &CancellationToken,
) -> Result<Vec<MediaInfo>> {
    let details = original
        .track_details
        .as_ref()
        .ok_or_else(|| AppError::new("trackLink"))?;
    let excluded = original
        .track_audio
        .as_ref()
        .map(|audio| audio.url.as_str());
    let versions = find_audio(runtime, details, excluded, 3, cancel).await;
    if cancel.is_cancelled() {
        return Err(AppError::new("cancelled"));
    }
    Ok(versions
        .into_iter()
        .map(|(audio, media)| {
            let mut version = original.clone();
            version.key.clone_from(&media.key);
            version.track_details = None;
            set_audio(&mut version, audio, media);
            version
        })
        .collect())
}

fn set_audio(info: &mut MediaInfo, audio: TrackAudio, media: MediaInfo) {
    info.id = media.id;
    info.duration = media.duration;
    info.formats = media.formats;
    info.track_audio = Some(audio);
}

async fn spotify_lookup(client: &Client, shared: &Url) -> Result<(Url, Details)> {
    let (url, oembed) = if shared.host_str() == Some("spotify.link") {
        let oembed = spotify_oembed(client, shared)
            .await
            .ok_or_else(|| AppError::new("trackLookup"))?;
        let url = spotify_embed_track(&oembed.html).ok_or_else(|| AppError::new("trackLink"))?;
        (url, Some(oembed))
    } else {
        (shared.clone(), None)
    };
    let id = url.path().rsplit('/').next().expect("canonical track ID");
    if let Some(details) = spotify_page_details(client, id).await {
        return Ok((url, details));
    }
    let oembed = match oembed {
        Some(embed) => Some(embed),
        None => spotify_oembed(client, &url).await,
    };
    Ok((
        url,
        Details {
            title: oembed.and_then(|embed| display_text(&embed.title)),
            ..Details::default()
        },
    ))
}

async fn spotify_page_details(client: &Client, id: &str) -> Option<Details> {
    let page = Url::parse(&format!("https://open.spotify.com/embed/track/{id}")).ok()?;
    let body = read(client, page, "text/html", HTML_LIMIT).await?;
    spotify_details(&String::from_utf8_lossy(&body), id)
}

async fn spotify_oembed(client: &Client, url: &Url) -> Option<SpotifyEmbed> {
    let mut endpoint = Url::parse("https://open.spotify.com/oembed").expect("static endpoint");
    endpoint.query_pairs_mut().append_pair("url", url.as_str());
    read(client, endpoint, "application/json", OEMBED_LIMIT)
        .await
        .and_then(|body| serde_json::from_slice::<SpotifyEmbed>(&body).ok())
        .filter(|data| data.provider_name == "Spotify")
}

async fn read(client: &Client, url: Url, media_type: &str, limit: usize) -> Option<Vec<u8>> {
    let mut response = client
        .get(url)
        .header(header::ACCEPT, media_type)
        .send()
        .await
        .ok()?;
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)?
        .to_str()
        .ok()?;
    if !response.status().is_success()
        || !content_type
            .split(';')
            .next()?
            .trim()
            .eq_ignore_ascii_case(media_type)
        || response
            .content_length()
            .is_some_and(|length| length > limit as u64)
    {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if body.len() + chunk.len() > limit {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    Some(body)
}

fn spotify_embed_track(html: &str) -> Option<Url> {
    let document = Html::parse_fragment(html);
    let selector = Selector::parse("iframe[src]").expect("static selector");
    let url = media_url(document.select(&selector).next()?.attr("src")?).ok()?;
    let id = url.path().strip_prefix("/embed/track/")?;
    if url.scheme() != "https"
        || url.host_str() != Some("open.spotify.com")
        || url.port().is_some()
        || !spotify_id(id)
    {
        return None;
    }
    Url::parse(&format!("https://open.spotify.com/track/{id}")).ok()
}

fn spotify_details(html: &str, id: &str) -> Option<Details> {
    let document = Html::parse_document(html);
    let selector =
        Selector::parse("script#__NEXT_DATA__[type='application/json']").expect("static selector");
    let data: Value =
        serde_json::from_str(document.select(&selector).next()?.text().next()?).ok()?;
    let entity = data.pointer("/props/pageProps/state/data/entity")?;
    if entity["type"].as_str()? != "track" || entity["id"].as_str()? != id {
        return None;
    }
    Some(Details {
        title: Some(display_text(entity["name"].as_str()?)?),
        artist: entity
            .pointer("/artists/0/name")
            .and_then(Value::as_str)
            .and_then(display_text),
        duration: entity["duration"]
            .as_f64()
            .and_then(|ms| seconds(ms / 1_000.0)),
    })
}

fn yandex_details(html: &str, track: &Url) -> Option<Details> {
    let document = Html::parse_document(html);
    let canonical = media_url(meta(&document, "og:url")?).ok()?;
    // Yandex can publish the canonical URL with HTTP and place tags after </head>.
    if !same_yandex_track(&canonical, track) {
        return None;
    }
    let title = display_text(meta(&document, "og:title")?)?;
    let artist = meta(&document, "og:description")
        .and_then(|description| description.split_once(" • "))
        .and_then(|(artist, _)| display_text(artist));
    let selector = Selector::parse("script[type='application/ld+json']").expect("static selector");
    let recording = document.select(&selector).take(16).find_map(|element| {
        let data: Value = serde_json::from_str(element.text().next()?).ok()?;
        let url = media_url(data["url"].as_str()?).ok()?;
        (data["@type"].as_str() == Some("MusicRecording") && same_yandex_track(&url, track))
            .then_some(data)
    });
    Some(Details {
        title: Some(title),
        artist: recording
            .as_ref()
            .and_then(|track| {
                track
                    .pointer("/byArtist/name")
                    .or_else(|| track.pointer("/byArtist/0/name"))
            })
            .and_then(Value::as_str)
            .and_then(display_text)
            .or(artist),
        duration: recording
            .as_ref()
            .and_then(|track| track["duration"].as_str())
            .and_then(iso_duration),
    })
}

fn same_yandex_track(url: &Url, track: &Url) -> bool {
    url.host_str().and_then(provider) == Some(Provider::Yandex)
        && url.port().is_none()
        && track_path(url)
            .is_some_and(|path| path.rsplit('/').next() == track.path().rsplit('/').next())
}

async fn lane_lookup(client: &Client, html: &str, track: &Url) -> Option<Details> {
    let (mut details, spotify_id) = lane_details(html, track)?;
    if let Some(id) = spotify_id
        && let Some(reference) = spotify_page_details(client, &id).await
        && same_track_details(&details, &reference)
    {
        details.duration = reference.duration;
    }
    Some(details)
}

fn lane_details(html: &str, track: &Url) -> Option<(Details, Option<String>)> {
    let document = Html::parse_document(html);
    let canonical = media_url(meta(&document, "og:url")?).ok()?;
    if canonical.scheme() != "https"
        || canonical.host_str() != track.host_str()
        || canonical.port().is_some()
        || track_path(&canonical).as_deref() != Some(track.path())
    {
        return None;
    }
    let selector = Selector::parse("article[data-track-id]").expect("static selector");
    let id = document
        .select(&selector)
        .next()
        .and_then(|element| element.attr("data-track-id"))
        .filter(|id| spotify_id(id))
        .map(str::to_owned);
    Some((
        Details {
            title: Some(display_text(meta(&document, "og:title")?)?),
            artist: meta(&document, "og:description").and_then(display_text),
            duration: None,
        },
        id,
    ))
}

fn same_track_details(left: &Details, right: &Details) -> bool {
    let matches = |first: Option<&str>, second: Option<&str>| {
        first
            .zip(second)
            .is_some_and(|(a, b)| normalized(a) == normalized(b))
    };
    matches(left.title.as_deref(), right.title.as_deref())
        && matches(left.artist.as_deref(), right.artist.as_deref())
}

fn meta<'a>(document: &'a Html, property: &str) -> Option<&'a str> {
    let selector = Selector::parse("meta[property][content]").expect("static selector");
    document.select(&selector).find_map(|element| {
        (element.attr("property") == Some(property))
            .then(|| element.attr("content"))
            .flatten()
    })
}

fn iso_duration(value: &str) -> Option<f64> {
    let mut rest = value.strip_prefix("PT")?;
    let mut total = 0.0;
    for (suffix, unit) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
        if let Some((amount, tail)) = rest.split_once(suffix) {
            let amount = amount.parse::<f64>().ok()?;
            if !amount.is_finite() || amount < 0.0 {
                return None;
            }
            total += amount * unit;
            rest = tail;
        }
    }
    rest.is_empty().then(|| seconds(total)).flatten()
}

fn seconds(value: f64) -> Option<f64> {
    (value.is_finite() && value > 0.0).then_some(value)
}

#[derive(Clone, Copy)]
enum AudioPlatform {
    SoundCloud,
    YouTube,
}

impl AudioPlatform {
    fn search_prefix(self) -> &'static str {
        match self {
            Self::SoundCloud => "scsearch8:",
            Self::YouTube => "ytsearch8:",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::SoundCloud => "SoundCloud",
            Self::YouTube => "YouTube",
        }
    }

    fn url(self, entry: &Value) -> Option<Url> {
        match self {
            Self::SoundCloud => {
                let mut url = media_url(entry["webpage_url"].as_str()?).ok()?;
                let segments: Vec<_> = url.path().trim_end_matches('/').split('/').collect();
                if url.scheme() != "https"
                    || url.host_str() != Some("soundcloud.com")
                    || url.port().is_some()
                    || segments.len() != 3
                    || !segments[1..].iter().all(|slug| {
                        (1..=128).contains(&slug.len())
                            && slug.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
                            })
                    })
                {
                    return None;
                }
                url.set_query(None);
                url.set_fragment(None);
                Some(url)
            }
            Self::YouTube => {
                let id = entry["id"].as_str()?;
                if id.len() != 11
                    || !id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                {
                    return None;
                }
                Url::parse(&format!("https://www.youtube.com/watch?v={id}")).ok()
            }
        }
    }
}

async fn find_audio(
    runtime: &Runtime,
    details: &Details,
    excluded: Option<&str>,
    limit: usize,
    cancel: &CancellationToken,
) -> Vec<(TrackAudio, MediaInfo)> {
    let (Some(title), Some(artist)) = (details.title.as_deref(), details.artist.as_deref()) else {
        return vec![];
    };
    let artist = artist.split(", ").next().unwrap_or_default();
    let normal_title = normalized(title);
    let alternate_title = normalized_with_short_i(title, 'j');
    let normal_artist = normalized(artist);
    if normal_title.is_empty() || normal_artist.is_empty() {
        return vec![];
    }
    let deadline = Instant::now() + MATCH_TIMEOUT;
    let matches = |data: &Value| {
        matches_recording(&normal_title, &normal_artist, data)
            || (alternate_title != normal_title
                && matches_recording(&alternate_title, &normal_artist, data))
    };
    let mut recordings = Vec::new();
    let mut seen = HashSet::new();
    let probes = if limit == 1 { 2 } else { 4 };
    let qualified = format!("{artist} {title}");
    // The title-only query can find a differently credited upload. It uses the same checks below.
    let searches = [
        (AudioPlatform::SoundCloud, qualified.as_str()),
        (AudioPlatform::SoundCloud, title),
        (AudioPlatform::YouTube, qualified.as_str()),
        (AudioPlatform::YouTube, title),
    ];
    for (platform, term) in searches {
        let query = format!("{}{term}", platform.search_prefix());
        let Some(search) =
            engine_json(runtime, &query, &["--flat-playlist"], deadline, cancel).await
        else {
            continue;
        };
        let Some(entries) = search["entries"].as_array() else {
            continue;
        };
        let mut candidates: Vec<_> = entries
            .iter()
            .take(8)
            .filter_map(|entry| {
                let duration = seconds(entry["duration"].as_f64()?)?;
                if !matches(entry) || !close_duration(details.duration, duration) {
                    return None;
                }
                Some((platform.url(entry)?, duration))
            })
            .collect();
        if let Some(expected) = details.duration {
            candidates.sort_by(|left, right| {
                (left.1 - expected)
                    .abs()
                    .total_cmp(&(right.1 - expected).abs())
            });
        }
        for (url, duration) in candidates
            .into_iter()
            .filter(|(url, _)| excluded != Some(url.as_str()) && seen.insert(url.clone()))
            .take(probes)
        {
            let Some(data) =
                engine_json(runtime, url.as_str(), &["--no-playlist"], deadline, cancel).await
            else {
                continue;
            };
            if !data["extractor_key"]
                .as_str()
                .is_some_and(|key| key.eq_ignore_ascii_case(platform.label()))
                || !matches(&data)
            {
                continue;
            }
            let Ok(mut media) = downloader::parse_media(&data, url.as_str()) else {
                continue;
            };
            if media.live
                || !media.duration.is_some_and(|actual| {
                    close_duration(Some(duration), actual)
                        && close_duration(details.duration, actual)
                })
            {
                continue;
            }
            media
                .formats
                .retain(|format| format.audio_codec.is_some() && !format.id.ends_with("_preview"));
            if !media.formats.is_empty() {
                recordings.push((
                    TrackAudio {
                        url: url.into(),
                        platform: platform.label().into(),
                        title: media.title.clone(),
                    },
                    media,
                ));
                if recordings.len() == limit {
                    return recordings;
                }
            }
        }
    }
    recordings
}

async fn engine_json(
    runtime: &Runtime,
    input: &str,
    args: &[&str],
    deadline: Instant,
    cancel: &CancellationToken,
) -> Option<Value> {
    let remaining = deadline.checked_duration_since(Instant::now())?;
    if cancel.is_cancelled() {
        return None;
    }
    let mut cmd = runtime.downloader(9, 0).ok()?;
    cmd.args(["--dump-single-json", "--skip-download"])
        .args(args)
        .args(["--", input]);
    let bytes = processes::capture(
        &mut cmd,
        cancel,
        remaining.min(Duration::from_secs(16)),
        12 * 1024 * 1024,
    )
    .await
    .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn normalized(value: &str) -> String {
    normalized_with_short_i(value, 'y')
}

fn normalized_with_short_i(value: &str, short_i: char) -> String {
    const LETTERS: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
    const ROMAN: [&str; 33] = [
        "a", "b", "v", "g", "d", "e", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r",
        "s", "t", "u", "f", "h", "ts", "ch", "sh", "shch", "", "y", "", "e", "yu", "ya",
    ];
    let composed: String = value.nfc().collect();
    let words = composed
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ");
    let mut result = String::with_capacity(words.len());
    for ch in words.chars() {
        if ch == 'й' {
            result.push(short_i);
        } else if let Some(index) = LETTERS.chars().position(|letter| letter == ch) {
            result.push_str(ROMAN[index]);
        } else {
            result.push(ch);
        }
    }
    result
}

fn matches_recording(title: &str, artist: &str, entry: &Value) -> bool {
    let Some(candidate) = downloader::clean(&entry["title"], 500).map(|value| normalized(&value))
    else {
        return false;
    };
    let matches = |base: &str| {
        candidate == base
            || candidate.strip_prefix(base).is_some_and(|suffix| {
                matches!(
                    suffix,
                    " official audio"
                        | " audio"
                        | " official video"
                        | " official music video"
                        | " official lyric video"
                        | " official visualizer"
                        | " official visualiser"
                        | " premera ofitsialnogo klipa"
                        | " ofitsialnyy klip"
                        | " lyric video"
                        | " lyrics"
                        | " no copyright music"
                )
            })
    };
    matches(&format!("{artist} {title}"))
        || matches(&format!("{title} {artist}"))
        || matches(title)
            && ["artist", "channel", "uploader"].iter().any(|key| {
                downloader::clean(&entry[key], 300).is_some_and(|name| {
                    let name = normalized(&name);
                    name == artist
                        || name
                            .strip_prefix(artist)
                            .is_some_and(|suffix| matches!(suffix, " topic" | " official"))
                })
            })
}

fn close_duration(expected: Option<f64>, actual: f64) -> bool {
    expected.is_none_or(|expected| (expected - actual).abs() <= (expected * 0.04).clamp(4.0, 12.0))
}

fn display_text(value: &str) -> Option<String> {
    let value: String = value
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(300)
        .collect();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_catalog_track_paths_are_canonicalized() {
        let parse = |raw| TrackLink::parse(&crate::validate::media_url(raw).unwrap());
        assert_eq!(
            parse("https://open.spotify.com/intl-en/track/11dFghVXANMlKmJXsNCbNl?si=test")
                .unwrap()
                .unwrap()
                .url
                .as_str(),
            "https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl",
        );
        assert_eq!(
            parse("https://music.yandex.ru/iframe/#track/71263/419460")
                .unwrap()
                .unwrap()
                .url
                .as_str(),
            "https://music.yandex.ru/album/419460/track/71263",
        );
        assert_eq!(
            parse("https://share.sk-lane.com/share/Example_123?region=ru")
                .unwrap()
                .unwrap()
                .url
                .as_str(),
            "https://share.sk-lane.com/share/Example_123",
        );
        assert!(parse("https://open.spotify.com/playlist/11dFghVXANMlKmJXsNCbNl").is_err());
        assert!(parse("https://music.yandex.ru:8080/track/71263").is_err());
        assert!(parse("https://share.sk-lane.com/share/other%2Ftrack").is_err());
        assert!(
            parse("https://music.yandex.ru.example.org/track/71263")
                .unwrap()
                .is_none()
        );
        assert!(spotify_embed_track(r#"<iframe src="https://open.spotify.com/embed/album/11dFghVXANMlKmJXsNCbNl"></iframe>"#).is_none());
        assert!(spotify_embed_track(r#"<iframe src="https://open.spotify.com/embed/track/11dFghVXANMlKmJXsNCbNl?x=1&amp;y=2"></iframe>"#).is_some());
    }

    #[test]
    fn yandex_html_uses_matching_public_tags_and_ignores_the_page_shell() {
        let track = Url::parse("https://music.yandex.ru/album/419460/track/71263").unwrap();
        let markup = r#"<!doctype html><html><head><title>Яндекс Музыка</title></head><body>
            <meta content='Gimme &amp; Shelter' property='og:title'>
            <meta property='og:description' content='The Rolling Stones • Трек • 1971'>
            <meta property='og:url' content='http://music.yandex.ru/track/71263'>
            <script type='application/ld+json'>{"@type":"MusicRecording",
                "url":"https://music.yandex.ru/album/419460/track/71263", "duration":"PT4M30S",
                "byArtist":{"name":"The Rolling Stones"}}</script>
            </body></html>"#;
        let details = yandex_details(markup, &track).unwrap();
        assert_eq!(details.title.as_deref(), Some("Gimme & Shelter"));
        assert_eq!(details.artist.as_deref(), Some("The Rolling Stones"));
        assert_eq!(details.duration, Some(270.0));
        assert!(yandex_details("<html><title>Яндекс Музыка</title></html>", &track).is_none());
        assert!(yandex_details(&markup.replace("/track/71263", "/track/999"), &track).is_none());
        assert!(
            yandex_details(&markup.replace("music.yandex.ru", "example.org"), &track).is_none()
        );
    }

    #[test]
    fn spotify_and_lane_read_only_metadata_for_the_requested_track() {
        let spotify = r#"<script id='__NEXT_DATA__' type='application/json'>
            {"props":{"pageProps":{"state":{"data":{"entity":{"type":"track","id":"example",
            "name":"Demo", "artists":[{"name":"Artist"}],"duration":123456}}}}}}</script>"#;
        let details = spotify_details(spotify, "example").unwrap();
        assert_eq!(details.title.as_deref(), Some("Demo"));
        assert_eq!(details.artist.as_deref(), Some("Artist"));
        assert_eq!(details.duration, Some(123.456));
        assert!(spotify_details(spotify, "different").is_none());

        let url = Url::parse("https://share.sk-lane.com/share/example").unwrap();
        let lane = r#"<meta property='og:url' content='https://share.sk-lane.com/share/example'>
            <meta property='og:title' content='Demo &amp; Song'><meta property='og:description' content='Artist'>
            <article data-track-id='abcdefghijklmnopqrstuv'></article>"#;
        let (details, reference) = lane_details(lane, &url).unwrap();
        assert_eq!(details.title.as_deref(), Some("Demo & Song"));
        assert_eq!(details.artist.as_deref(), Some("Artist"));
        assert_eq!(reference.as_deref(), Some("abcdefghijklmnopqrstuv"));
        assert!(
            lane_details(&lane.replace("abcdefghijklmnopqrstuv", "invalid"), &url)
                .unwrap()
                .1
                .is_none()
        );
        assert!(lane_details(&lane.replace("/example'", "/other'"), &url).is_none());
    }

    #[test]
    fn accepts_credited_recordings_and_rejects_different_versions() {
        let title = normalized("Тест & Audio");
        let artist = normalized("Artist Name");
        let matches = |entry| matches_recording(&title, &artist, &entry);
        assert!(matches(
            serde_json::json!({"title":"Artist Name - Тест & Audio (Official Audio)"})
        ));
        assert!(matches(
            serde_json::json!({"title":"Artist Name - Тест & Audio (Official Lyric Video)"})
        ));
        assert_eq!(normalized("отрезаи\u{0306}"), normalized("отрезай"));
        assert_eq!(normalized_with_short_i("отрезай", 'j'), "otrezaj");
        assert!(matches(
            serde_json::json!({"title":"Тест & Audio", "channel":"Artist Name - Topic"})
        ));
        assert!(!matches(
            serde_json::json!({"title":"Тест & Audio", "uploader":"Cover Artist"})
        ));
        assert!(!matches(
            serde_json::json!({"title":"Artist Name - Тест & Audio (Live)"})
        ));
        let title = normalized("Демо");
        let artist = normalized("Misha Belyh");
        assert!(matches_recording(
            &title,
            &artist,
            &serde_json::json!({
                "title": "Демо",
                "uploader": "Миша Белых",
            })
        ));
        assert!(!matches_recording(
            &title,
            &artist,
            &serde_json::json!({
                "title": "Демо (Remix)",
                "uploader": "Миша Белых",
            })
        ));
        assert!(close_duration(Some(125.0), 127.0));
        assert!(!close_duration(Some(125.0), 30.0));
        assert!(
            AudioPlatform::SoundCloud
                .url(&serde_json::json!({
                    "webpage_url": "https://soundcloud.com/artist/track?tracking=1"
                }))
                .is_some_and(|url| url.as_str() == "https://soundcloud.com/artist/track")
        );
        assert!(
            AudioPlatform::SoundCloud
                .url(&serde_json::json!({
                    "webpage_url": "https://soundcloud.com.example.org/artist/track"
                }))
                .is_none()
        );
    }
}
