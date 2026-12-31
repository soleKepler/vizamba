use std::time::Duration;

use serde::Deserialize;

pub const USER_AGENT: &str = concat!("Vizamba/", env!("CARGO_PKG_VERSION"), " (https://github.com/soleKepler/vizamba)");
const API: &str = "https://en.wikipedia.org/w/api.php";
const MUSICBRAINZ: &str = "https://musicbrainz.org/ws/2/artist";
const WIKIDATA: &str = "https://www.wikidata.org/w/api.php";
const AUDIODB: &str = "https://www.theaudiodb.com/api/v1/json/123";
const MUSICBRAINZ_GAP: Duration = Duration::from_millis(1100);

static MUSICBRAINZ_NEXT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

fn musicbrainz_turn() -> Duration {
    let now = std::time::Instant::now();
    let mut next = MUSICBRAINZ_NEXT.lock().unwrap_or_else(|e| e.into_inner());
    let at = next.map_or(now, |t| t.max(now));
    *next = Some(at + MUSICBRAINZ_GAP);
    at - now
}

async fn musicbrainz_json(http: &reqwest::Client, url: url::Url) -> Result<String, Error> {
    let mut last = Error::NotFound;
    for attempt in 0..2 {
        tokio::time::sleep(musicbrainz_turn()).await;
        match get_json(http, url.clone()).await {
            Ok(body) => return Ok(body),
            Err(Error::Status(code)) if matches!(code, 502 | 503) && attempt == 0 => {
                last = Error::Status(code);
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
            Err(e) => return Err(e),
        }
    }
    Err(last)
}
const MAX_JSON: u64 = 2 * 1024 * 1024;
const MAX_IMAGE: u64 = 6 * 1024 * 1024;
const MUSIC_WORDS: [&str; 16] = [
    "singer", "band", "musician", "rapper", "composer", "songwriter", "duo", "group", "dj", "producer", "vocalist", "guitarist", "pianist", "trio", "orchestra", "rock",
];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not reach Wikipedia: {0}")]
    Network(String),
    #[error("Wikipedia answered with an error ({0})")]
    Status(u16),
    #[error("the answer was not understood: {0}")]
    Format(String),
    #[error("no Wikipedia article about this artist was found")]
    NotFound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub title: String,
    pub text: String,
    pub page_url: String,
    pub image_url: Option<String>,
    pub lang: String,
}

#[derive(Deserialize)]
struct Reply {
    query: Option<Query>,
}

#[derive(Deserialize)]
struct Query {
    #[serde(default)]
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    title: String,
    #[serde(default)]
    extract: String,
    #[serde(default)]
    fullurl: String,
    thumbnail: Option<Thumbnail>,
}

#[derive(Deserialize)]
struct Thumbnail {
    source: String,
}

fn simple(name: &str) -> String {
    // Only an ending in brackets is left out ("Alex G (musician)"): "(G)I-dle" keeps its first ones.
    let name = name.trim();
    let base = name.strip_suffix(')').and_then(|n| n.rfind(" (").map(|at| &n[..at])).unwrap_or(name);
    base.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

fn about_music(extract: &str) -> bool {
    let head: String = extract.chars().take(600).collect::<String>().to_lowercase();
    head.split(|c: char| !c.is_alphanumeric()).any(|w| MUSIC_WORDS.contains(&w))
}

pub fn pick(json: &str, artist: &str) -> Result<Found, Error> {
    let reply: Reply = serde_json::from_str(json).map_err(|e| Error::Format(e.to_string()))?;
    let pages = reply.query.map(|q| q.pages).unwrap_or_default();
    let wanted = simple(artist);
    let best = pages
        .into_iter()
        .filter(|p| !p.extract.trim().is_empty() && about_music(&p.extract))
        .find(|p| {
            let t = simple(&p.title);
            !wanted.is_empty() && !t.is_empty() && (t == wanted || t.contains(&wanted) || wanted.contains(&t))
        })
        .ok_or(Error::NotFound)?;
    Ok(Found { title: best.title, text: best.extract.trim().to_string(), page_url: best.fullurl, image_url: best.thumbnail.map(|t| t.source), lang: "en".to_string() })
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default()
}

pub async fn fetch(artist: &str) -> Result<(Found, Option<Vec<u8>>), Error> {
    let http = client();
    let query = format!("{artist} (band OR musician OR singer OR rapper OR group OR composer OR DJ)");
    let url = url::Url::parse_with_params(
        API,
        &[
            ("action", "query"),
            ("generator", "search"),
            ("gsrsearch", query.as_str()),
            ("gsrlimit", "6"),
            ("prop", "extracts|pageimages|info"),
            ("inprop", "url"),
            ("exintro", "1"),
            ("explaintext", "1"),
            ("exlimit", "6"),
            ("piprop", "thumbnail"),
            ("pithumbsize", "640"),
            ("format", "json"),
            ("formatversion", "2"),
        ],
    )
    .map_err(|e| Error::Format(e.to_string()))?;
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|e| Error::Network(e.to_string()))?;
    if !response.status().is_success() {
        return Err(Error::Status(response.status().as_u16()));
    }
    let body = crate::net::read_capped(response, MAX_JSON).await.map_err(|_| Error::Format("too big".into()))?;
    let found = pick(&String::from_utf8_lossy(&body), artist)?;
    let image = match &found.image_url {
        Some(url) if url.starts_with("https://") => match http.get(url).send().await {
            Ok(r) if r.status().is_success() => crate::net::read_capped(r, MAX_IMAGE).await.ok(),
            _ => None,
        },
        _ => None,
    };
    Ok((found, image))
}


pub fn clean_biography(html: &str) -> (String, Option<String>) {
    let mut text = String::with_capacity(html.len());
    let mut link: Option<String> = None;
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>').map(|i| open + i) else {
            rest = "";
            break;
        };
        let tag = &rest[open + 1..close];
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_ascii_lowercase();
        if name == "a" && !tag.starts_with('/') && link.is_none() {
            if let Some(at) = tag.find("href=") {
                let value = &tag[at + 5..];
                let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'');
                link = match quote {
                    Some(q) => value[1..].split(q).next().map(str::to_string),
                    None => value.split_whitespace().next().map(str::to_string),
                }
                .filter(|u| u.starts_with("https://"));
            }
        }
        if matches!(name.as_str(), "br" | "p") {
            text.push('\n');
        }
        rest = &rest[close + 1..];
    }
    text.push_str(rest);
    let text = text.replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&");
    let mut paragraphs: Vec<String> = text.split('\n').map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    if paragraphs.last().is_some_and(|l| l.to_lowercase().starts_with("read more on")) {
        paragraphs.pop();
    }
    (paragraphs.join("\n\n"), link)
}

#[derive(Deserialize)]
struct MbSearch {
    #[serde(default)]
    artists: Vec<MbArtist>,
}

#[derive(Deserialize)]
struct MbArtist {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    score: u32,
}

pub fn musicbrainz_pick(json: &str, artist: &str) -> Option<String> {
    let reply: MbSearch = serde_json::from_str(json).ok()?;
    let wanted = simple(artist);
    if wanted.is_empty() {
        return None;
    }
    reply.artists.into_iter().find(|a| a.score >= 90 && simple(&a.name) == wanted).map(|a| a.id)
}

#[derive(Debug, Default, PartialEq)]
pub struct MbLinks {
    pub wikidata: Option<String>,
    pub wikipedia: Vec<(String, String)>,
}

pub fn musicbrainz_links(json: &str) -> MbLinks {
    let mut links = MbLinks::default();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return links };
    for relation in v["relations"].as_array().into_iter().flatten() {
        let Some(url) = relation["url"]["resource"].as_str() else { continue };
        if let Some(q) = url.strip_prefix("https://www.wikidata.org/wiki/") {
            if q.starts_with('Q') && q[1..].chars().all(|c| c.is_ascii_digit()) {
                links.wikidata = Some(q.to_string());
            }
        } else if let Some(rest) = url.strip_prefix("https://") {
            if let Some((host, path)) = rest.split_once(".wikipedia.org/wiki/") {
                if !host.is_empty() && !host.contains('.') {
                    links.wikipedia.push((host.to_string(), url_decode(path)));
                }
            }
        }
    }
    links
}

fn url_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'_' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn wikidata_title(json: &str, qid: &str, langs: &[String]) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let links = &v["entities"][qid]["sitelinks"];
    langs.iter().chain(std::iter::once(&"en".to_string())).find_map(|lang| {
        let title = links[format!("{lang}wiki")]["title"].as_str()?;
        Some((lang.clone(), title.to_string()))
    })
}

fn extract_for(json: &str, lang: &str) -> Result<Found, Error> {
    let reply: Reply = serde_json::from_str(json).map_err(|e| Error::Format(e.to_string()))?;
    let page = reply.query.map(|q| q.pages).unwrap_or_default().into_iter().find(|p| !p.extract.trim().is_empty()).ok_or(Error::NotFound)?;
    Ok(Found { title: page.title, text: page.extract.trim().to_string(), page_url: page.fullurl, image_url: page.thumbnail.map(|t| t.source), lang: lang.to_string() })
}

async fn get_json(http: &reqwest::Client, url: url::Url) -> Result<String, Error> {
    let response = http.get(url).send().await.map_err(|e| Error::Network(e.to_string()))?;
    if !response.status().is_success() {
        return Err(Error::Status(response.status().as_u16()));
    }
    let body = crate::net::read_capped(response, MAX_JSON).await.map_err(|_| Error::Format("too big".into()))?;
    Ok(String::from_utf8_lossy(&body).to_string())
}

async fn image_of(http: &reqwest::Client, url: Option<&str>) -> Option<Vec<u8>> {
    let url = url.filter(|u| u.starts_with("https://"))?;
    let r = http.get(url).send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    crate::net::read_capped(r, MAX_IMAGE).await.ok()
}

async fn wikipedia_page(http: &reqwest::Client, lang: &str, title: &str) -> Result<Found, Error> {
    if lang.is_empty() || !lang.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        return Err(Error::NotFound);
    }
    let url = url::Url::parse_with_params(
        &format!("https://{lang}.wikipedia.org/w/api.php"),
        &[
            ("action", "query"),
            ("titles", title),
            ("redirects", "1"),
            ("prop", "extracts|pageimages|info"),
            ("inprop", "url"),
            ("exintro", "1"),
            ("explaintext", "1"),
            ("piprop", "thumbnail"),
            ("pithumbsize", "640"),
            ("format", "json"),
            ("formatversion", "2"),
        ],
    )
    .map_err(|e| Error::Format(e.to_string()))?;
    extract_for(&get_json(http, url).await?, lang)
}

pub async fn fetch_wikipedia(artist: &str, mbid: Option<&str>, langs: &[String]) -> Result<(Found, Option<Vec<u8>>), Error> {
    let http = client();
    let mut id = mbid.map(str::to_string);
    if id.is_none() {
        let url = url::Url::parse_with_params(MUSICBRAINZ, &[("query", format!("artist:\"{}\"", artist.replace('"', " ")).as_str()), ("limit", "5"), ("fmt", "json")]).map_err(|e| Error::Format(e.to_string()))?;
        if let Ok(json) = musicbrainz_json(&http, url).await {
            id = musicbrainz_pick(&json, artist);
        }
    }
    if let Some(id) = id {
        if let Ok(Some(found)) = article_of(&http, &id, langs).await {
            return Ok(found);
        }
    }
    fetch(artist).await
}

fn is_mbid(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The article (and its picture) of the artist with this MusicBrainz id, found through the links MusicBrainz holds for them:
/// never by searching for the name. `None` when there is no article.
pub async fn wikipedia_by_id(mbid: &str, langs: &[String]) -> Result<Option<(Found, Option<Vec<u8>>)>, Error> {
    article_of(&client(), mbid, langs).await
}

async fn article_of(http: &reqwest::Client, id: &str, langs: &[String]) -> Result<Option<(Found, Option<Vec<u8>>)>, Error> {
    if !is_mbid(id) {
        return Ok(None);
    }
    let url = url::Url::parse_with_params(&format!("{MUSICBRAINZ}/{id}"), &[("inc", "url-rels"), ("fmt", "json")]).map_err(|e| Error::Format(e.to_string()))?;
    let links = musicbrainz_links(&musicbrainz_json(http, url).await?);
    let mut chosen: Option<(String, String)> = None;
    if let Some(qid) = &links.wikidata {
        let sites: Vec<String> = langs.iter().map(|l| format!("{l}wiki")).chain(std::iter::once("enwiki".to_string())).collect();
        if let Ok(url) = url::Url::parse_with_params(WIKIDATA, &[("action", "wbgetentities"), ("ids", qid.as_str()), ("props", "sitelinks"), ("sitefilter", sites.join("|").as_str()), ("format", "json")]) {
            if let Ok(entity) = get_json(http, url).await {
                chosen = wikidata_title(&entity, qid, langs);
            }
        }
    }
    if chosen.is_none() {
        chosen = langs.iter().chain(std::iter::once(&"en".to_string())).find_map(|l| links.wikipedia.iter().find(|(h, _)| h == l).cloned()).or_else(|| links.wikipedia.first().cloned());
    }
    let Some((lang, title)) = chosen else { return Ok(None) };
    match wikipedia_page(http, &lang, &title).await {
        Ok(found) => {
            let image = image_of(http, found.image_url.as_deref()).await;
            Ok(Some((found, image)))
        }
        Err(Error::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The artist of a release called `album` among MusicBrainz's answer, if an artist credited on it is called `artist`.
pub fn release_group_artist(json: &str, artist: &str, album: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let (wanted, title) = (simple(artist), simple(album));
    if wanted.is_empty() || title.is_empty() {
        return None;
    }
    v["release-groups"].as_array()?.iter().filter(|g| g["title"].as_str().is_some_and(|t| simple(t) == title)).find_map(|g| {
        g["artist-credit"].as_array()?.iter().find_map(|c| {
            let id = c["artist"]["id"].as_str().filter(|i| is_mbid(i))?;
            c["artist"]["name"].as_str().is_some_and(|n| simple(n) == wanted).then(|| id.to_string())
        })
    })
}

/// The MusicBrainz id of the artist called `artist` who released one of `albums`: a name alone belongs to many, a name
/// together with an album in the library is a sure match. At most three albums are tried.
pub async fn mbid_by_album(artist: &str, albums: &[String]) -> Result<Option<String>, Error> {
    let http = client();
    let plain = |s: &str| s.replace(['"', '\\'], " ");
    for album in albums.iter().filter(|a| !a.trim().is_empty()).take(3) {
        let query = format!("releasegroup:\"{}\" AND artist:\"{}\"", plain(album), plain(artist));
        let url = url::Url::parse_with_params("https://musicbrainz.org/ws/2/release-group", &[("query", query.as_str()), ("limit", "5"), ("fmt", "json")]).map_err(|e| Error::Format(e.to_string()))?;
        match musicbrainz_json(&http, url).await {
            Ok(json) => {
                if let Some(id) = release_group_artist(&json, artist, album) {
                    return Ok(Some(id));
                }
            }
            Err(Error::NotFound) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

pub fn audiodb_thumb(json: &str, artist: &str, by_id: bool) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let wanted = simple(artist);
    v["artists"].as_array()?.iter().find_map(|a| {
        if !by_id && simple(a["strArtist"].as_str()?) != wanted {
            return None;
        }
        a["strArtistThumb"].as_str().filter(|u| u.starts_with("https://")).map(str::to_string)
    })
}

pub async fn fetch_audiodb_image(artist: &str, mbid: Option<&str>) -> Result<Option<Vec<u8>>, Error> {
    let http = client();
    let (url, by_id) = match mbid {
        Some(id) if id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') => (url::Url::parse_with_params(&format!("{AUDIODB}/artist-mb.php"), &[("i", id)]), true),
        _ => (url::Url::parse_with_params(&format!("{AUDIODB}/search.php"), &[("s", artist)]), false),
    };
    let json = get_json(&http, url.map_err(|e| Error::Format(e.to_string()))?).await?;
    Ok(image_of(&http, audiodb_thumb(&json, artist, by_id).as_deref()).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn musicbrainzs_own_answer_about_a_release_is_understood() {
        // The shape of a real answer (2026-12-04), cut to the fields that are read and a few around them.
        let json = r#"{"count":1,"release-groups":[{"id":"b1392450-e666-3926-a536-22c65f834433","score":100,"title":"OK Computer","primary-type":"Album","artist-credit":[{"name":"Radiohead","artist":{"id":"a74b1b7f-71a5-4011-9441-d0b5e4122711","name":"Radiohead","sort-name":"Radiohead","aliases":[]}}]}]}"#;
        assert_eq!(release_group_artist(json, "Radiohead", "OK Computer").as_deref(), Some("a74b1b7f-71a5-4011-9441-d0b5e4122711"));
    }

    #[test]
    fn an_artist_is_sure_only_by_name_and_one_of_their_albums_together() {
        let json = r#"{"release-groups":[{"title":"Glass","artist-credit":[{"artist":{"id":"aaaa-1","name":"Other"}}]},{"title":"Glass","artist-credit":[{"artist":{"id":"bbbb-2","name":"Nova"}}]}]}"#;
        assert_eq!(release_group_artist(json, "Nova", "Glass").as_deref(), Some("bbbb-2"));
        assert_eq!(release_group_artist(json, "Nova", "Paper"), None);
        assert_eq!(release_group_artist(json, "Mira", "Glass"), None);
        assert_eq!(release_group_artist("no", "Nova", "Glass"), None);
    }

    const REPLY: &str = r#"{"query":{"pages":[
        {"title":"Motive (disambiguation)","extract":"A motive is a reason for doing something.","fullurl":"https://en.wikipedia.org/wiki/Motive"},
        {"title":"Motive (band)","extract":"Motive is an American rock band formed in 2010.\n\nThe group released three albums.","fullurl":"https://en.wikipedia.org/wiki/Motive_(band)","thumbnail":{"source":"https://upload.wikimedia.org/x.jpg"}},
        {"title":"Motive Records","extract":"Motive Records is a record label.","fullurl":"https://en.wikipedia.org/wiki/Motive_Records"}
    ]}}"#;

    #[test]
    fn the_article_that_is_about_a_musician_with_the_artists_name_is_picked() {
        let f = pick(REPLY, "Motive").unwrap();
        assert_eq!(f.title, "Motive (band)");
        assert!(f.text.contains("three albums"));
        assert_eq!(f.image_url.as_deref(), Some("https://upload.wikimedia.org/x.jpg"));
        assert!(f.page_url.ends_with("Motive_(band)"));
    }

    #[test]
    fn an_artist_nobody_wrote_about_is_not_found_and_garbage_is_an_error() {
        assert!(matches!(pick(REPLY, "Zzzz Unknown"), Err(Error::NotFound)));
        assert!(matches!(pick("not json", "Motive"), Err(Error::Format(_))));
        assert!(matches!(pick(r#"{"query":{"pages":[]}}"#, "Motive"), Err(Error::NotFound)));
    }

    #[test]
    fn names_are_compared_without_case_punctuation_or_the_part_in_brackets() {
        assert_eq!(simple("Motive (band)"), "motive");
        assert_eq!(simple("AC/DC"), "acdc");
        assert!(about_music("Beyoncé is an American singer and songwriter."));
        assert!(!about_music("A motive is a reason."));
    }

    #[test]
    fn a_server_biography_loses_its_markup_and_read_more_link_but_keeps_the_link() {
        let html = "Daft Punk &amp; friends were a duo.<br>They said &quot;hello&quot;.\n<a href=\"https://www.last.fm/music/Daft+Punk\">Read more on Last.fm</a>. User-contributed text is available under CC BY-SA";
        let (text, link) = clean_biography(html);
        assert!(text.starts_with("Daft Punk & friends were a duo."), "{text}");
        assert!(text.contains("\"hello\""));
        assert!(!text.contains('<'));
        assert_eq!(link.as_deref(), Some("https://www.last.fm/music/Daft+Punk"));
        assert_eq!(clean_biography("").0, "");
        assert_eq!(clean_biography("<a href=\"http://insecure.example\">x</a>").1, None);
    }

    #[test]
    fn musicbrainz_is_trusted_only_for_a_confident_exact_name() {
        let json = r#"{"artists":[{"id":"a1","name":"Daft Punk Tribute","score":95},{"id":"056e4f3e-d505-4dad-8ec1-d04f521cbb56","name":"Daft Punk","score":100},{"id":"x","name":"Daft Punk","score":40}]}"#;
        assert_eq!(musicbrainz_pick(json, "daft punk").as_deref(), Some("056e4f3e-d505-4dad-8ec1-d04f521cbb56"));
        assert_eq!(musicbrainz_pick(json, "Daft"), None);
        assert_eq!(musicbrainz_pick("nope", "Daft Punk"), None);
        assert_eq!(musicbrainz_pick(json, ""), None);
    }

    #[test]
    fn links_to_wikidata_and_wikipedia_are_found_among_the_relations() {
        let json = r#"{"relations":[{"url":{"resource":"https://www.wikidata.org/wiki/Q185828"}},{"url":{"resource":"https://commons.wikimedia.org/wiki/File:X.jpg"}},{"url":{"resource":"https://tr.wikipedia.org/wiki/Daft_Punk"}},{"url":{"resource":"https://fr.wikipedia.org/wiki/Fran%C3%A7ois"}},{"url":{"resource":"https://evil.example/wiki/Q1"}}]}"#;
        let links = musicbrainz_links(json);
        assert_eq!(links.wikidata.as_deref(), Some("Q185828"));
        assert_eq!(links.wikipedia, vec![("tr".to_string(), "Daft Punk".to_string()), ("fr".to_string(), "François".to_string())]);
        assert_eq!(musicbrainz_links("nope"), MbLinks::default());
    }

    #[test]
    fn the_wikipedia_language_follows_the_users_order_and_falls_back_to_english() {
        let json = r#"{"entities":{"Q1":{"sitelinks":{"enwiki":{"title":"Daft Punk"},"trwiki":{"title":"Daft Punk (TR)"}}}}}"#;
        let tr = wikidata_title(json, "Q1", &["tr".to_string()]).unwrap();
        assert_eq!(tr, ("tr".to_string(), "Daft Punk (TR)".to_string()));
        let de = wikidata_title(json, "Q1", &["de".to_string()]).unwrap();
        assert_eq!(de.0, "en");
        assert_eq!(wikidata_title(json, "Q2", &[]), None);
    }

    #[test]
    fn a_page_by_title_needs_no_guessing_and_the_audiodb_picture_must_match_the_name() {
        let json = r#"{"query":{"pages":[{"title":"Daft Punk","extract":"Daft Punk were a duo.","fullurl":"https://tr.wikipedia.org/wiki/Daft_Punk"}]}}"#;
        let f = extract_for(json, "tr").unwrap();
        assert_eq!((f.lang.as_str(), f.title.as_str()), ("tr", "Daft Punk"));
        assert!(matches!(extract_for(r#"{"query":{"pages":[{"title":"X","missing":true}]}}"#, "en"), Err(Error::NotFound)));
        let audiodb = r#"{"artists":[{"strArtist":"Daft Punk","strArtistThumb":"https://r2.theaudiodb.com/a.jpg"}]}"#;
        assert_eq!(audiodb_thumb(audiodb, "Daft Punk", false).as_deref(), Some("https://r2.theaudiodb.com/a.jpg"));
        assert_eq!(audiodb_thumb(audiodb, "Someone Else", false), None);
        assert!(audiodb_thumb(audiodb, "Someone Else", true).is_some());
        assert_eq!(audiodb_thumb(r#"{"artists":null}"#, "x", false), None);
        assert_eq!(url_decode("Fran%C3%A7ois_Truffaut%"), "François Truffaut%");
        assert_eq!(url_decode("100%日本"), "100%日本");
        assert_eq!(url_decode("%zz%4"), "%zz%4");
    }
}
