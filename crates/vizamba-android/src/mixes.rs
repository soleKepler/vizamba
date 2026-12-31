//! Mixes for the phone: the daily run (`vizamba_core::mixes`), the sharing switch and KEEP.

use serde_json::{json, Value};
use vizamba_core::activity::ActivityClient;
use vizamba_core::mixes::{self, Outcome, Reason, Run};

use crate::session::Session;

impl Session {
    fn mixes_service(&self) -> Result<ActivityClient, String> {
        let address = self.activity_address().ok_or_else(|| "the activity service is not set up".to_string())?;
        let mut service = ActivityClient::new(&address).map_err(|e| e.to_string())?;
        let auth = self.client_auth()?;
        self.rt_block_on(service.login(&auth)).map_err(|e| e.to_string())?;
        Ok(service)
    }

    /// `mixesRun {date, mayRead, name}`, `mixesSwitch {on}` and `mixesKeep {id, name}`. Each waits on the network.
    pub fn mixes_call(&self, call: &str, args: &Value) -> Result<Value, String> {
        let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let flag = |key: &str| args.get(key).and_then(Value::as_bool).unwrap_or(false);
        match call {
            "mixesRun" => self.mixes_run(&text("date"), flag("mayRead"), &text("name")),
            "mixesSwitch" => self.mixes_switch(flag("on")),
            "mixesKeep" => self.mixes_keep(&text("id"), &text("name")),
            other => Err(format!("no such call: {other}")),
        }
    }

    /// `{state: "off"|"old"|"server"|"waiting"|"done", playlist, changed}`: brings today's playlist up to date and
    /// the stored library with it.
    fn mixes_run(&self, date: &str, may_read: bool, name: &str) -> Result<Value, String> {
        let server = self.client()?.clone();
        let (service, me, library) = (self.mixes_service()?, self.me(), self.library_now());
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        // The phone has no Avoid, so nothing is left out for it.
        let run = Run { server: &server, service: &service, me: &me, songs: &library.songs, avoided: &|_| false, date, seed, may_read, name };
        let outcome = self.rt_block_on(mixes::run_today(run)).map_err(crate::words::mixes)?;
        Ok(match outcome {
            Outcome::Unsupported(Reason::ServiceTooOld) => json!({ "state": "old" }),
            Outcome::Unsupported(Reason::NotNavidrome) => json!({ "state": "server" }),
            Outcome::Off => json!({ "state": "off", "changed": self.drop_mixes(None)? }),
            Outcome::Waiting => json!({ "state": "waiting" }),
            Outcome::Done(None) => json!({ "state": "done", "playlist": null, "changed": false }),
            Outcome::Done(Some(list)) => {
                let dropped = self.drop_mixes(Some(&list.playlist.id))?;
                let held = self.hold_playlist(&list)?;
                json!({ "state": "done", "playlist": list.playlist.id, "changed": dropped || held })
            }
        })
    }

    fn mixes_switch(&self, on: bool) -> Result<Value, String> {
        let server = self.client()?.clone();
        let service = self.mixes_service()?;
        self.rt_block_on(mixes::switch(&server, &service, on)).map_err(crate::words::mixes)?;
        let changed = !on && self.drop_mixes(None)?;
        Ok(json!({ "changed": changed }))
    }

    /// Copies a mix into an ordinary playlist of the server, which stays. One copy a day: the name carries the date, so
    /// with a playlist of this name already there the answer is that one, with `already`.
    fn mixes_keep(&self, id: &str, name: &str) -> Result<Value, String> {
        let server = self.client()?.clone();
        let library = self.library_now();
        let mix = library.playlists.iter().find(|p| p.playlist.id == id && mixes::is_mix(&p.playlist)).ok_or("that playlist is not a mix")?;
        let me = self.me();
        let made = self.rt_block_on(async {
            // The server is asked: the copy may have been made on the computer since the last sync.
            let there = server.playlists().await?.into_iter().find(|p| p.name == name && !mixes::is_mix(p) && p.owner.as_deref().is_none_or(|o| o.eq_ignore_ascii_case(&me))).map(|p| p.id);
            let already = there.is_some();
            let id = match there {
                Some(id) => id,
                None => server.create_playlist_id(name, &mix.song_ids).await?,
            };
            let (playlist, songs) = server.playlist(&id).await?;
            Ok::<_, vizamba_core::subsonic::Error>((already, vizamba_storage::model::PlaylistContents { playlist, song_ids: songs.into_iter().map(|s| s.id).collect() }))
        });
        let (already, list) = made.map_err(|e| crate::words::mixes(e.into()))?;
        self.hold_playlist(&list)?;
        Ok(if already { json!({ "playlist": list.playlist.id, "already": true }) } else { json!({ "playlist": list.playlist.id }) })
    }
}
