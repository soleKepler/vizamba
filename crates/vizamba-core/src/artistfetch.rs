//! Asking for one artist's biography and picture, from the sources that are wanted.

use std::sync::Arc;

use crate::artistinfo;
use crate::subsonic::Client;

#[derive(Debug, Clone, Copy, Default)]
pub struct Wanted {
    pub server: bool,
    pub wikipedia: bool,
    pub audiodb: bool,
}

impl Wanted {
    pub fn any(self) -> bool {
        self.server || self.wikipedia || self.audiodb
    }
}

#[derive(Debug, Clone, Default)]
pub struct Fetched {
    pub text: String,
    pub source: String,
    pub title: String,
    pub url: String,
    pub image: Option<Vec<u8>>,
    /// The MusicBrainz id the server gave, if it was asked and gave one.
    pub mbid: Option<String>,
}

pub async fn fetch_artist(client: Option<Arc<Client>>, id: String, name: String, want: Wanted, langs: Vec<String>, need_image: bool) -> Result<Fetched, String> {
    let mut out = Fetched::default();
    let mut mbid: Option<String> = None;
    let mut first_error: Option<String> = None;
    if want.server {
        if let Some(client) = &client {
            match client.artist_info(&id).await {
                Ok(bio) => {
                    mbid = bio.musicbrainz_id.clone();
                    if !bio.text.is_empty() {
                        let from_lastfm = bio.url.as_deref().is_some_and(|u| u.contains("last.fm"));
                        out.text = bio.text;
                        out.source = "server".to_string();
                        out.title = if from_lastfm { "Last.fm".to_string() } else { String::new() };
                        out.url = bio.url.unwrap_or_default();
                    }
                }
                Err(e) => first_error = Some(format!("your server could not tell: {e}")),
            }
        }
    }
    if out.text.is_empty() && want.wikipedia {
        match artistinfo::fetch_wikipedia(&name, mbid.as_deref(), &langs).await {
            Ok((found, image)) => {
                out.text = found.text;
                out.source = format!("wikipedia:{}", found.lang);
                out.title = found.title;
                out.url = found.page_url;
                out.image = image;
            }
            Err(e) => first_error = first_error.or(Some(e.to_string())),
        }
    }
    if out.image.is_none() && need_image && want.wikipedia && out.source == "server" {
        if let Ok((_, image)) = artistinfo::fetch_wikipedia(&name, mbid.as_deref(), &langs).await {
            out.image = image;
        }
    }
    if out.image.is_none() && need_image && want.audiodb {
        match artistinfo::fetch_audiodb_image(&name, mbid.as_deref()).await {
            Ok(image) => out.image = image,
            Err(e) => first_error = first_error.or(Some(e.to_string())),
        }
    }
    out.mbid = mbid;
    if out.text.is_empty() && out.image.is_none() {
        return Err(first_error.unwrap_or_else(|| "nothing was found for this artist".to_string()));
    }
    Ok(out)
}

pub fn source_line(source: &str) -> (String, bool) {
    match source {
        "server" => ("From your server:".to_string(), false),
        s if s.starts_with("wikipedia:") => {
            let lang = &s["wikipedia:".len()..];
            (if lang == "en" || lang.is_empty() { "From Wikipedia, CC BY-SA:".to_string() } else { format!("From Wikipedia ({lang}), CC BY-SA:") }, true)
        }
        _ => ("From Wikipedia, CC BY-SA:".to_string(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_line_names_where_the_text_came_from() {
        assert_eq!(source_line("server").0, "From your server:");
        assert_eq!(source_line("wikipedia:tr").0, "From Wikipedia (tr), CC BY-SA:");
        assert_eq!(source_line("wikipedia:en").0, "From Wikipedia, CC BY-SA:");
        assert_eq!(source_line("").0, "From Wikipedia, CC BY-SA:");
    }

    #[test]
    fn with_no_source_wanted_nothing_is_asked_and_the_answer_is_an_error() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let result = runtime.block_on(fetch_artist(None, "a".into(), "Name".into(), Wanted::default(), Vec::new(), true));
        assert!(result.is_err());
        assert!(!Wanted::default().any());
        assert!(Wanted { server: true, ..Default::default() }.any());
    }
}
