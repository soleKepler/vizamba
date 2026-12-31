use serde::{Deserialize, Serialize};
use vizamba_storage::model::{Album, Song};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Artist,
    Album,
    Song,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Artist => crate::i18n::tr("artist"),
            Kind::Album => crate::i18n::tr("album"),
            Kind::Song => crate::i18n::tr("song"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Avoided {
    items: Vec<Item>,
}

impl Avoided {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn has(&self, kind: Kind, id: &str) -> bool {
        self.items.iter().any(|i| i.kind == kind && i.id == id)
    }

    pub fn artist(&self, id: &str) -> bool {
        self.has(Kind::Artist, id)
    }

    pub fn album(&self, album: &Album) -> bool {
        self.has(Kind::Album, &album.id) || album.artist_id.as_deref().is_some_and(|a| self.artist(a)) || album.artists.iter().any(|a| a.id.as_deref().is_some_and(|id| self.artist(id)))
    }

    pub fn song(&self, song: &Song) -> bool {
        self.has(Kind::Song, &song.id)
            || song.album_id.as_deref().is_some_and(|a| self.has(Kind::Album, a))
            || song.artist_id.as_deref().is_some_and(|a| self.artist(a))
            || song.artists.iter().any(|a| a.id.as_deref().is_some_and(|id| self.artist(id)))
    }

    pub fn toggle(&mut self, item: Item) -> bool {
        match self.items.iter().position(|i| i.kind == item.kind && i.id == item.id) {
            Some(at) => {
                self.items.remove(at);
                false
            }
            None => {
                self.items.push(item);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(id: &str, album: &str, artist: &str) -> Song {
        serde_json::from_value(json!({"id": id, "title": id, "albumId": album, "artistId": artist})).unwrap()
    }
    fn album(id: &str, artist: &str) -> Album {
        serde_json::from_value(json!({"id": id, "name": id, "artistId": artist})).unwrap()
    }
    fn item(kind: Kind, id: &str) -> Item {
        Item { kind, id: id.into(), name: id.into() }
    }

    #[test]
    fn a_song_with_several_credited_artists_is_avoided_when_any_of_them_is() {
        let mut a = Avoided::default();
        a.toggle(item(Kind::Artist, "guest"));
        let duet: Song = serde_json::from_value(json!({"id": "s", "title": "Duet", "artistId": "main", "artists": [{"id": "main", "name": "Main"}, {"id": "guest", "name": "Guest"}]})).unwrap();
        assert!(a.song(&duet));
        let album: Album = serde_json::from_value(json!({"id": "al", "name": "al", "artists": [{"id": "guest", "name": "Guest"}]})).unwrap();
        assert!(a.album(&album));
    }

    #[test]
    fn avoiding_an_artist_covers_their_albums_and_songs() {
        let mut a = Avoided::default();
        assert!(a.toggle(item(Kind::Artist, "ar1")));
        assert!(a.album(&album("al1", "ar1")));
        assert!(!a.album(&album("al2", "ar2")));
        assert!(a.song(&song("s1", "al1", "ar1")));
        assert!(!a.song(&song("s2", "al2", "ar2")));
    }

    #[test]
    fn avoiding_an_album_covers_its_songs_but_not_the_artist() {
        let mut a = Avoided::default();
        a.toggle(item(Kind::Album, "al1"));
        assert!(a.song(&song("s1", "al1", "ar1")));
        assert!(!a.song(&song("s3", "al3", "ar1")));
        assert!(!a.artist("ar1"));
    }

    #[test]
    fn toggling_twice_stops_avoiding_and_the_list_is_written_as_a_plain_array() {
        let mut a = Avoided::default();
        assert!(a.toggle(item(Kind::Song, "s1")));
        assert!(a.has(Kind::Song, "s1"));
        let text = serde_json::to_string(&a).unwrap();
        assert!(text.starts_with('['));
        let back: Avoided = serde_json::from_str(&text).unwrap();
        assert_eq!(back, a);
        assert!(!a.toggle(item(Kind::Song, "s1")));
        assert!(a.is_empty());
    }
}
