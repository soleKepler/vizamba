use vizamba_core::subsonic::Client;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(songs), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: export_lyrics <folder of songs named by id> <output folder>");
        return;
    };
    let settings = dirs::config_dir().map(|d| d.join("vizamba").join("settings.json")).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let field = |k: &str| settings.as_ref().and_then(|s| s[k].as_str()).unwrap_or("").to_string();
    let (url, user) = (field("server_url"), field("server_user"));
    if url.is_empty() || user.is_empty() {
        eprintln!("Vizamba has no saved server login (Settings > Server)");
        return;
    }
    let account = format!("{user}@{}", url.trim().trim_end_matches('/'));
    let Some(password) = ["vizamba", "soundera", "soundgaze"].iter().find_map(|s| keyring::Entry::new(s, &account).ok().and_then(|e| e.get_password().ok())) else {
        eprintln!("no saved password found in the system keyring");
        return;
    };
    let client = Client::new(&url, &user, &password).expect("address");
    std::fs::create_dir_all(out).expect("output folder");
    let mut ids: Vec<String> = std::fs::read_dir(songs)
        .expect("songs folder")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string()))
        .collect();
    ids.sort();
    ids.dedup();
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let (mut kept, mut plain, mut none) = (0, 0, 0);
    for id in ids {
        match runtime.block_on(client.lyrics(&id)) {
            Ok(Some(l)) => {
                let timed = l.lines.iter().filter(|x| !x.words.is_empty()).count();
                let lines: Vec<serde_json::Value> = l
                    .lines
                    .iter()
                    .map(|x| {
                        serde_json::json!({
                            "start_ms": x.start_ms,
                            "text": x.text,
                            "words": x.words.iter().map(|w| serde_json::json!({"at_ms": w.at_ms, "at_char": w.at_char})).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                let doc = serde_json::json!({"id": id, "synced": l.synced, "lines": lines});
                std::fs::write(format!("{out}/{id}.json"), serde_json::to_string(&doc).unwrap()).expect("write");
                if timed > 0 {
                    kept += 1;
                    println!("{id}: {} lines, {timed} with word times", l.lines.len());
                } else {
                    plain += 1;
                    println!("{id}: {} lines, line times only", l.lines.len());
                }
            }
            Ok(None) => none += 1,
            Err(e) => println!("{id}: {e}"),
        }
    }
    println!("word-timed: {kept}, line-timed only: {plain}, no lyrics: {none}");
}
