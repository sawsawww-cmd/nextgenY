use crate::domain::{AppError, MediaInfo, Result, Source};
use reqwest::{Client, header, redirect};
use scraper::{Html, Selector};
use serde::Deserialize;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use url::Url;

const HTML_LIMIT: usize = 1024 * 1024;
const OEMBED_LIMIT: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Provider {
    Spotify,
    Yandex,
}

pub struct TrackLink {
    provider: Provider,
    url: Url,
}

#[derive(Default)]
struct Details {
    title: Option<String>,
    artist: Option<String>,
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

    pub async fn analyze(&self, source: Source, cancel: &CancellationToken) -> Result<MediaInfo> {
        let client = Client::builder()
            .https_only(true)
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .user_agent(concat!("nextgenY/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| AppError::new("trackLookup"))?;
        let (platform, url, details) = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(AppError::new("cancelled")),
            result = self.lookup(&client) => result?,
        };
        Ok(MediaInfo {
            key: uuid::Uuid::new_v4().to_string(),
            source,
            id: None,
            title: details.title.unwrap_or_default(),
            author: details.artist,
            date: None,
            duration: None,
            start_hint: None,
            platform: platform.into(),
            track_url: Some(url.to_string()),
            formats: vec![],
            thumbnails: vec![],
            subtitles: vec![],
            live: false,
        })
    }

    async fn lookup(&self, client: &Client) -> Result<(&'static str, Url, Details)> {
        match self.provider {
            Provider::Spotify => {
                let short = self.url.host_str() == Some("spotify.link");
                let mut endpoint = self.url.clone();
                endpoint
                    .set_host(Some("open.spotify.com"))
                    .expect("static host");
                endpoint.set_path("/oembed");
                endpoint
                    .query_pairs_mut()
                    .append_pair("url", self.url.as_str());
                let embed = read(client, endpoint, "application/json", OEMBED_LIMIT)
                    .await
                    .and_then(|body| serde_json::from_slice::<SpotifyEmbed>(&body).ok())
                    .filter(|data| data.provider_name == "Spotify");
                let url = if short {
                    spotify_embed_track(
                        &embed
                            .as_ref()
                            .ok_or_else(|| AppError::new("trackLookup"))?
                            .html,
                    )
                    .ok_or_else(|| AppError::new("trackLink"))?
                } else {
                    self.url.clone()
                };
                let title = embed.and_then(|data| display_text(&data.title));
                Ok((
                    "Spotify",
                    url,
                    Details {
                        title,
                        artist: None,
                    },
                ))
            }
            Provider::Yandex => {
                let details = read(client, self.url.clone(), "text/html", HTML_LIMIT)
                    .await
                    .and_then(|body| yandex_details(&String::from_utf8_lossy(&body), &self.url))
                    .unwrap_or_default();
                Ok(("Yandex Music", self.url.clone(), details))
            }
        }
    }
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
    let url = crate::validate::media_url(document.select(&selector).next()?.attr("src")?).ok()?;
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

fn yandex_details(html: &str, track: &Url) -> Option<Details> {
    let document = Html::parse_document(html);
    let selector = Selector::parse("meta[property][content]").expect("static selector");
    let tag = |property| {
        document.select(&selector).find_map(|element| {
            (element.attr("property") == Some(property))
                .then(|| element.attr("content"))
                .flatten()
        })
    };
    let canonical = crate::validate::media_url(tag("og:url")?).ok()?;
    // Yandex can publish the canonical URL with HTTP and place tags after </head>.
    if canonical.host_str().and_then(provider) != Some(Provider::Yandex)
        || canonical.port().is_some()
        || track_path(&canonical)?.rsplit('/').next() != track.path().rsplit('/').next()
    {
        return None;
    }
    let title = display_text(tag("og:title")?)?;
    let artist = tag("og:description")
        .and_then(|description| description.split_once(" • "))
        .and_then(|(artist, _)| display_text(artist));
    Some(Details {
        title: Some(title),
        artist,
    })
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
        assert!(parse("https://open.spotify.com/playlist/11dFghVXANMlKmJXsNCbNl").is_err());
        assert!(parse("https://music.yandex.ru:8080/track/71263").is_err());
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
            </body></html>"#;
        let details = yandex_details(markup, &track).unwrap();
        assert_eq!(details.title.as_deref(), Some("Gimme & Shelter"));
        assert_eq!(details.artist.as_deref(), Some("The Rolling Stones"));
        assert!(yandex_details("<html><title>Яндекс Музыка</title></html>", &track).is_none());
        assert!(yandex_details(&markup.replace("/track/71263", "/track/999"), &track).is_none());
        assert!(
            yandex_details(&markup.replace("music.yandex.ru", "example.org"), &track).is_none()
        );
    }
}
