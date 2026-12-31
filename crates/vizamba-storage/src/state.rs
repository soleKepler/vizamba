//! Small pieces of app state that should not be lost: pinned sidebar items and plays that
//! have not reached the server yet. Writes are durable.

use std::sync::Arc;

use redb::{Database, Durability, ReadableDatabase, ReadableTable};

use crate::db::{Storage, PENDING_SCROBBLES, PINS, PLAYS};
use crate::error::Result;
use crate::model::{PendingScrobble, PlayStat, Pin};
use crate::stored::{decode, encode, pin_kind_code, pin_kind_from, PinV1, PlayV1, StoredPin, StoredPlay};

pub struct StateRepo {
    db: Arc<Database>,
}

impl Storage {
    pub fn state(&self) -> StateRepo {
        StateRepo { db: self.db.clone() }
    }
}

impl StateRepo {
    /// Count one more play of a song (durable). Returns its new count.
    pub fn record_play(&self, song_id: &str, at_ms: u64) -> Result<u32> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        let count = {
            let mut table = write.open_table(PLAYS)?;
            let old = match table.get(song_id)? {
                Some(v) => {
                    let StoredPlay::V1(p) = decode(v.value())?;
                    p.count
                }
                None => 0,
            };
            let count = old.saturating_add(1);
            let value = encode(&StoredPlay::V1(PlayV1 { count, last_ms: at_ms }))?;
            table.insert(song_id, value.as_slice())?;
            count
        };
        write.commit()?;
        Ok(count)
    }

    /// Every played song, most played first (ties: the one played last first).
    pub fn play_stats(&self) -> Result<Vec<PlayStat>> {
        let read = self.db.begin_read()?;
        let table = read.open_table(PLAYS)?;
        let mut rows = Vec::new();
        for row in table.iter()? {
            let (k, v) = row?;
            let StoredPlay::V1(p) = decode(v.value())?;
            rows.push(PlayStat { song_id: k.value().to_string(), count: p.count, last_ms: p.last_ms });
        }
        rows.sort_by(|a, b| b.count.cmp(&a.count).then(b.last_ms.cmp(&a.last_ms)).then(a.song_id.cmp(&b.song_id)));
        Ok(rows)
    }

    /// Pins in the order they were made.
    pub fn pins(&self) -> Result<Vec<Pin>> {
        let read = self.db.begin_read()?;
        let table = read.open_table(PINS)?;
        let mut rows = Vec::new();
        for row in table.iter()? {
            let (k, v) = row?;
            let (kind, id) = k.value();
            let StoredPin::V1(p) = decode(v.value())?;
            if let Some(kind) = pin_kind_from(kind) {
                rows.push((p.order, Pin { kind, id: id.to_string(), name: p.name }));
            }
        }
        rows.sort_by_key(|(order, _)| *order);
        Ok(rows.into_iter().map(|(_, p)| p).collect())
    }

    /// Pin it, or unpin it if it is pinned. Returns whether it is pinned afterwards.
    pub fn toggle_pin(&self, pin: &Pin) -> Result<bool> {
        let key = (pin_kind_code(pin.kind), pin.id.as_str());
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        let pinned = {
            let mut table = write.open_table(PINS)?;
            if table.remove(key)?.is_some() {
                false
            } else {
                let mut next = 0u64;
                for row in table.iter()? {
                    let (_, v) = row?;
                    let StoredPin::V1(p) = decode(v.value())?;
                    next = next.max(p.order + 1);
                }
                let value = encode(&StoredPin::V1(PinV1 { name: pin.name.clone(), order: next }))?;
                table.insert(key, value.as_slice())?;
                true
            }
        };
        write.commit()?;
        Ok(pinned)
    }

    /// Put the pins in this order (the sidebar's, after one was dragged). A pin that is not in `order` keeps its place after them.
    pub fn reorder_pins(&self, order: &[Pin]) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            let mut table = write.open_table(PINS)?;
            for (i, pin) in order.iter().enumerate() {
                let key = (pin_kind_code(pin.kind), pin.id.as_str());
                let name = match table.get(key)? {
                    Some(v) => {
                        let StoredPin::V1(p) = decode(v.value())?;
                        p.name
                    }
                    None => continue,
                };
                let value = encode(&StoredPin::V1(PinV1 { name, order: i as u64 }))?;
                table.insert(key, value.as_slice())?;
            }
            // Pins the caller did not name sort after the named ones, in the order they had.
            let mut rest = Vec::new();
            for row in table.iter()? {
                let (k, v) = row?;
                let (kind, id) = k.value();
                let StoredPin::V1(p) = decode(v.value())?;
                if !order.iter().any(|o| pin_kind_code(o.kind) == kind && o.id == id) {
                    rest.push((kind, id.to_string(), p));
                }
            }
            for (j, (kind, id, p)) in rest.into_iter().enumerate() {
                let value = encode(&StoredPin::V1(PinV1 { name: p.name, order: (order.len() + j) as u64 }))?;
                table.insert((kind, id.as_str()), value.as_slice())?;
            }
        }
        write.commit()?;
        Ok(())
    }

    // ---- plays not yet sent to the server ----

    pub fn add_scrobble(&self, s: &PendingScrobble) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            write.open_table(PENDING_SCROBBLES)?.insert((s.started_ms, s.song_id.as_str()), ())?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn remove_scrobble(&self, s: &PendingScrobble) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        let had = {
            let mut t = write.open_table(PENDING_SCROBBLES)?;
            let had = t.remove((s.started_ms, s.song_id.as_str()))?.is_some();
            had
        };
        write.commit()?;
        Ok(had)
    }

    /// Forget the plays that wait: they are of a login that was left, and no other server or user is told of them.
    pub fn clear_scrobbles(&self) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        write.open_table(PENDING_SCROBBLES)?.retain(|_, _| false)?;
        write.commit()?;
        Ok(())
    }

    /// Oldest first.
    pub fn pending_scrobbles(&self) -> Result<Vec<PendingScrobble>> {
        let read = self.db.begin_read()?;
        let table = read.open_table(PENDING_SCROBBLES)?;
        let mut out = Vec::new();
        for row in table.iter()? {
            let (k, _) = row?;
            let (at, id) = k.value();
            out.push(PendingScrobble { song_id: id.to_string(), started_ms: at });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PinKind;

    fn pin(kind: PinKind, id: &str) -> Pin {
        Pin { kind, id: id.into(), name: format!("name {id}") }
    }

    #[test]
    fn pins_toggle_keep_their_order_and_tell_kinds_apart() {
        let s = Storage::in_memory().unwrap();
        assert!(s.state().toggle_pin(&pin(PinKind::Album, "z")).unwrap());
        assert!(s.state().toggle_pin(&pin(PinKind::Artist, "a")).unwrap());
        assert!(s.state().toggle_pin(&pin(PinKind::Playlist, "a")).unwrap()); // same id, other kind
        let ids: Vec<_> = s.state().pins().unwrap().into_iter().map(|p| (p.kind, p.id)).collect();
        assert_eq!(ids, [(PinKind::Album, "z".to_string()), (PinKind::Artist, "a".to_string()), (PinKind::Playlist, "a".to_string())]);
        assert!(!s.state().toggle_pin(&pin(PinKind::Artist, "a")).unwrap()); // unpinned
        assert_eq!(s.state().pins().unwrap().len(), 2);
        assert_eq!(s.state().pins().unwrap()[0].name, "name z");
    }

    #[test]
    fn pins_can_be_put_in_another_order_and_it_is_kept() {
        let s = Storage::in_memory().unwrap();
        for (k, id) in [(PinKind::Album, "a"), (PinKind::Playlist, "b"), (PinKind::Artist, "c")] {
            s.state().toggle_pin(&pin(k, id)).unwrap();
        }
        s.state().reorder_pins(&[pin(PinKind::Artist, "c"), pin(PinKind::Album, "a")]).unwrap();
        let ids: Vec<_> = s.state().pins().unwrap().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["c", "a", "b"]);
        // A new pin goes last.
        s.state().toggle_pin(&pin(PinKind::Playlist, "d")).unwrap();
        assert_eq!(s.state().pins().unwrap().last().unwrap().id, "d");
    }

    #[test]
    fn plays_are_counted_and_ranked() {
        let s = Storage::in_memory().unwrap();
        assert!(s.state().play_stats().unwrap().is_empty());
        assert_eq!(s.state().record_play("a", 100).unwrap(), 1);
        assert_eq!(s.state().record_play("b", 200).unwrap(), 1);
        assert_eq!(s.state().record_play("a", 300).unwrap(), 2);
        assert_eq!(s.state().record_play("c", 400).unwrap(), 1);
        let ranked: Vec<_> = s.state().play_stats().unwrap().into_iter().map(|p| (p.song_id, p.count, p.last_ms)).collect();
        // Most played first; equal counts: the more recent first.
        assert_eq!(ranked, [("a".to_string(), 2, 300), ("c".to_string(), 1, 400), ("b".to_string(), 1, 200)]);
    }

    #[test]
    fn unsent_plays_are_kept_until_removed() {
        let s = Storage::in_memory().unwrap();
        let (a, b) = (PendingScrobble { song_id: "s2".into(), started_ms: 2000 }, PendingScrobble { song_id: "s1".into(), started_ms: 1000 });
        s.state().add_scrobble(&a).unwrap();
        s.state().add_scrobble(&b).unwrap();
        s.state().add_scrobble(&a).unwrap(); // adding twice is harmless
        assert_eq!(s.state().pending_scrobbles().unwrap(), vec![b.clone(), a.clone()]); // oldest first
        assert!(s.state().remove_scrobble(&b).unwrap());
        assert!(!s.state().remove_scrobble(&b).unwrap());
        assert_eq!(s.state().pending_scrobbles().unwrap(), vec![a]);
    }
}
