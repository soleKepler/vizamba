//! The play queue, saved so it survives a restart (or a crash).
//!
//! Writes are durable: the queue is small and losing it would annoy.

use std::sync::Arc;

use redb::{Database, Durability, ReadableDatabase, ReadableTable};

use crate::db::{Storage, QUEUE_ENTRIES, QUEUE_STATE};
use crate::error::Result;
use crate::model::{QueueEntry, QueueSnapshot};
use crate::stored::{decode, encode, QueueStateV1, StoredQueueEntry, StoredQueueState};

const STATE_KEY: &str = "state";

pub struct QueueRepo {
    db: Arc<Database>,
}

impl Storage {
    pub fn queue(&self) -> QueueRepo {
        QueueRepo { db: self.db.clone() }
    }
}

impl QueueRepo {
    /// Replace the saved queue with this one.
    pub fn save(&self, q: &QueueSnapshot) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            write.delete_table(QUEUE_ENTRIES)?;
            let mut entries = write.open_table(QUEUE_ENTRIES)?;
            for e in &q.entries {
                entries.insert(e.id, encode(&StoredQueueEntry::from(e))?.as_slice())?;
            }
            let state = StoredQueueState::V1(QueueStateV1 {
                order: q.entries.iter().map(|e| e.id).collect(),
                current: q.current,
                position_ms: q.position_ms,
                shuffle: q.shuffle,
                shuffled: q.shuffled.clone(),
                repeat: q.repeat,
                next_id: q.next_id,
            });
            let mut st = write.open_table(QUEUE_STATE)?;
            st.insert(STATE_KEY, encode(&state)?.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    /// Only the playback position (cheap, so it can be saved every few seconds).
    pub fn save_position(&self, position_ms: u64) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            let mut st = write.open_table(QUEUE_STATE)?;
            let old = st.get(STATE_KEY)?.map(|v| v.value().to_vec());
            if let Some(bytes) = old {
                let StoredQueueState::V1(mut s) = decode(&bytes)?;
                s.position_ms = position_ms;
                st.insert(STATE_KEY, encode(&StoredQueueState::V1(s))?.as_slice())?;
            }
        }
        write.commit()?;
        Ok(())
    }

    /// The saved queue, if there is one. Entries are returned in their saved order.
    pub fn load(&self) -> Result<Option<QueueSnapshot>> {
        let read = self.db.begin_read()?;
        let st = read.open_table(QUEUE_STATE)?;
        let Some(bytes) = st.get(STATE_KEY)?.map(|v| v.value().to_vec()) else { return Ok(None) };
        let StoredQueueState::V1(s) = decode(&bytes)?;
        let table = read.open_table(QUEUE_ENTRIES)?;
        let mut entries = Vec::with_capacity(s.order.len());
        for id in &s.order {
            if let Some(v) = table.get(*id)? {
                let stored: StoredQueueEntry = decode(v.value())?;
                entries.push(QueueEntry::from(stored));
            }
        }
        Ok(Some(QueueSnapshot {
            entries,
            current: s.current,
            position_ms: s.position_ms,
            shuffle: s.shuffle,
            shuffled: s.shuffled,
            repeat: s.repeat,
            next_id: s.next_id,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::QueueMeta;

    fn sample() -> QueueSnapshot {
        QueueSnapshot {
            entries: vec![
                QueueEntry { id: 4, path: "/music/a.flac".into(), meta: None },
                QueueEntry {
                    id: 2,
                    path: "/cache/s1.flac".into(),
                    meta: Some(QueueMeta {
                        title: "Night Drive".into(),
                        artist: Some("Aurora".into()),
                        album: Some("Neon Hours".into()),
                        song_id: Some("s1".into()),
                        suffix: Some("flac".into()),
                        cover_art: Some("al-1".into()),
                    }),
                },
            ],
            current: Some(2),
            position_ms: 93_500,
            shuffle: true,
            shuffled: vec![2, 4],
            repeat: 1,
            next_id: 5,
        }
    }

    #[test]
    fn the_queue_round_trips_in_order() {
        let s = Storage::in_memory().unwrap();
        assert_eq!(s.queue().load().unwrap(), None);
        s.queue().save(&sample()).unwrap();
        assert_eq!(s.queue().load().unwrap(), Some(sample()));
    }

    #[test]
    fn saving_again_replaces_everything_and_the_position_updates_alone() {
        let s = Storage::in_memory().unwrap();
        s.queue().save(&sample()).unwrap();
        let mut smaller = sample();
        smaller.entries.truncate(1);
        smaller.current = Some(4);
        s.queue().save(&smaller).unwrap();
        assert_eq!(s.queue().load().unwrap().unwrap().entries.len(), 1); // the old second entry is gone
        s.queue().save_position(5_000).unwrap();
        let back = s.queue().load().unwrap().unwrap();
        assert_eq!((back.position_ms, back.current), (5_000, Some(4)));
    }

    #[test]
    fn it_survives_closing_and_reopening_the_file() {
        let dir = std::env::temp_dir().join(format!("sg-queue-{}", std::process::id()));
        let path = dir.join("db.redb");
        {
            let s = Storage::open(&path).unwrap();
            s.queue().save(&sample()).unwrap();
        } // closed
        let s = Storage::open(&path).unwrap();
        assert_eq!(s.queue().load().unwrap(), Some(sample()));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The bytes a released Vizamba wrote for `sample()`: the queue of an existing install has to keep loading.
    #[test]
    fn a_queue_saved_by_an_earlier_version_still_loads() {
        let s = Storage::in_memory().unwrap();
        let write = s.db.begin_write().unwrap();
        {
            let mut entries = write.open_table(QUEUE_ENTRIES).unwrap();
            let first: &[u8] = &[0, 4, 13, 47, 109, 117, 115, 105, 99, 47, 97, 46, 102, 108, 97, 99, 0];
            let second: &[u8] = &[
                0, 2, 14, 47, 99, 97, 99, 104, 101, 47, 115, 49, 46, 102, 108, 97, 99, 1, 11, 78, 105, 103, 104, 116, 32, 68, 114, 105, 118, 101, 1, 6, 65, 117, 114, 111, 114, 97, 1, 10, 78, 101, 111, 110, 32, 72, 111, 117,
                114, 115, 1, 2, 115, 49, 1, 4, 102, 108, 97, 99, 1, 4, 97, 108, 45, 49,
            ];
            entries.insert(4, first).unwrap();
            entries.insert(2, second).unwrap();
            let state: &[u8] = &[0, 2, 4, 2, 1, 2, 188, 218, 5, 1, 2, 2, 4, 1, 5];
            write.open_table(QUEUE_STATE).unwrap().insert(STATE_KEY, state).unwrap();
        }
        write.commit().unwrap();
        assert_eq!(s.queue().load().unwrap(), Some(sample()));
    }
}
