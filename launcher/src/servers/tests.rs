use super::*;
use std::io::{BufRead, BufReader, Write};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("horizon-servers-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn folder_names_are_plain() {
    assert_eq!(slug("Ludo's Survival!"), "ludo-s-survival");
    assert_eq!(slug("  "), "server");
    assert_eq!(slug("Été 2026"), "t-2026");
}

#[test]
fn create_asks_init_and_config_set() {
    let spec = NewServer {
        name: "Friends".into(),
        world: World::New {
            seed: " 12345 ".into(),
        },
        friends_only: true,
        players: vec!["Alex".into(), "Steve".into()],
        ..NewServer::default()
    };
    assert_eq!(
        init_args(&spec, "world", 25566).join(" "),
        "init --yes --eula --offline --world world --seed 12345 --port 25566 --whitelist \
         --player Alex --player Steve --op Alex"
    );
    let open = NewServer {
        friends_only: false,
        world: World::Copy("/saves/Old".into()),
        ..NewServer::default()
    };
    assert_eq!(
        init_args(&open, "old", 25565).join(" "),
        "init --yes --eula --offline --world old --port 25565 --no-whitelist"
    );
    let resources = if cfg!(windows) {
        Path::new(r"\\school\clubs\minecraft\core\v1\.local\horizon-client\26.3")
    } else {
        Path::new("/share/minecraft/core/v1/.local/horizon-client/26.3")
    };
    let args = settings_args(&spec, resources).join(" ");
    assert!(
        args.starts_with(
            "config set world.game_mode=survival world.difficulty=normal server.max_players=10 \
             server.motd=Friends server.online_mode=false panel.bind= engine.resources="
        ),
        "{args}"
    );
    // The game files are the build's prepared folder, read in place from the share.
    let tail = if cfg!(windows) {
        r"core\v1\.local\horizon-client\26.3"
    } else {
        "core/v1/.local/horizon-client/26.3"
    };
    // ...every player is put in the server's mode, whatever an earlier visit saved for them,
    // and the world is backed up every ten minutes: a club's session is shorter than the
    // supervisor's own period.
    assert!(
        args.ends_with(&format!(
            "{tail} backups.every=10m properties.force-gamemode=true \
             properties.op-permission-level=2"
        )),
        "{args}"
    );
}

/// An operator a hosted server made before the club's rule (at the level of a server's own, 4)
/// is brought back to what a student may be; one already there is left alone, and so is a file
/// that is not there.
#[test]
fn an_operator_is_no_more_than_the_club_lets_a_student_be() {
    let dir = scratch("operators");
    assert!(!cap_operators(&dir), "no operators yet");
    let op = |name: &str, level: u8| json!({"uuid": crate::identity::player_id(name), "name": name, "level": level, "bypassesPlayerLimit": false});
    fs::write(
        dir.join("ops.json"),
        serde_json::to_string(&vec![op("Marie", 4), op("Jean", 2)]).unwrap(),
    )
    .unwrap();
    assert!(cap_operators(&dir));
    let after: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(dir.join("ops.json")).unwrap()).unwrap();
    assert_eq!(after, vec![op("Marie", 2), op("Jean", 2)]);
    assert!(!cap_operators(&dir), "nothing more to bring back");
}

/// A server still knows players by a name of before (`Dmarie`) in its operators and in the list
/// of those who may join: each is carried to today's name and identifier; an entry of before goes
/// when today's is already there; a player nobody's book names is left alone.
#[test]
fn a_server_s_players_are_known_by_today_s_names() {
    let dir = scratch("names");
    let book = [("Dmarie", "Marie"), ("Jdupont", "Jean")].map(|(before, today)| {
        crate::identity::Renamed {
            before: crate::identity::player_id(before),
            today: today.to_owned(),
        }
    });
    assert!(!carry_names(&dir, &book), "no lists yet");
    fs::write(
        dir.join("ops.json"),
        serde_json::to_string(&vec![
            json!({"uuid": "old-marie", "name": "Dmarie", "level": 2}),
            json!({"uuid": "steve", "name": "Steve", "level": 2}),
        ])
        .unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("whitelist.json"),
        serde_json::to_string(&vec![
            json!({"uuid": "old-jean", "name": "Jdupont"}),
            json!({"uuid": "new-jean", "name": "Jean"}),
        ])
        .unwrap(),
    )
    .unwrap();
    assert!(carry_names(&dir, &book));
    assert_eq!(
        entries(&dir, "ops.json"),
        vec![
            ("Marie".to_owned(), crate::identity::player_id("Marie")),
            ("Steve".into(), "steve".into()),
        ]
    );
    // The level and the other fields stay.
    let ops: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(dir.join("ops.json")).unwrap()).unwrap();
    assert_eq!(ops[0]["level"], 2);
    // Today's Jean was already there: the one of before is not a player of this server any more.
    assert_eq!(
        entries(&dir, "whitelist.json"),
        vec![("Jean".to_owned(), "new-jean".to_owned())]
    );
    assert!(!carry_names(&dir, &book), "nothing more to carry");
}

/// The console of a hosted server refuses to forbid, pardon or send away a player, by whatever
/// road the command comes, and takes every other command.
#[test]
fn the_console_refuses_what_only_the_supervisor_decides() {
    for line in [
        "ban Marie",
        "/ban-ip 10.0.0.1",
        "  kick Marie ",
        "minecraft:pardon Marie",
        "pardon-ip 10.0.0.1",
        "execute as @a at @p run ban Marie",
        "execute run kick Marie",
        "execute as @a run execute run minecraft:ban Marie",
        "execute in minecraft:overworld positioned as @e[limit=1] run ban Marie",
    ] {
        let said = refused(line);
        assert!(said.is_some(), "{line}");
        assert!(said.unwrap().contains("supervisor"), "{line}");
    }
    for line in [
        "",
        "say Hello",
        "gamemode creative Marie",
        "whitelist add Marie",
        "stop",
        "execute as @a run tp Marie 0 64 0",
        "banlist",
        "kickme",
        "title Marie title {\"text\":\"ban\"}",
    ] {
        assert_eq!(refused(line), None, "{line}");
    }
}

/// A hosted server takes a port from the club's `[hosting]` range, never outside it.
#[test]
fn a_port_comes_from_the_clubs_range_and_none_is_free_when_all_are_taken() {
    let taken = [25565u16];
    assert_eq!(free_port(25565, 25575, &taken), Some(25566));
    assert_eq!(free_port(25565, 25575, &[25565, 25566]), Some(25567));
    // The whole range taken: no server is created.
    assert_eq!(free_port(25565, 25565, &[25565]), None);
    // A port another program holds (not one of `taken`) is skipped: 25565 is bound here.
    let held = std::net::TcpListener::bind(("127.0.0.1", 25565)).unwrap();
    assert_eq!(free_port(25565, 25567, &[]), Some(25566));
    drop(held);
    assert_eq!(free_port(25565, 25567, &[]), Some(25565));
}

#[test]
fn problems_say_what_to_do() {
    let dir = scratch("problems");
    fs::write(dir.join("server.toml"), "[server]\nport = 25566\n").unwrap();
    let port = Problem::explain_with(
        "",
        "[Server thread/WARN]: **** FAILED TO BIND TO PORT!\nThe exception was: Address already in use (os error 48)",
        &dir,
    );
    assert!(port.message.contains("25566"), "{}", port.message);
    assert_eq!(port.fix, Some(Fix::PortTaken));
    let files = Problem::explain_with(
        "horizon-server: no prepared game files. Horizon reads them from",
        "",
        &dir,
    );
    assert_eq!(files.fix, None);
    let other = Problem::explain_with("horizon-server: a server is already running in x", "", &dir);
    assert_eq!(other, Problem::plain("A server is already running in x"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn lists_and_status_read_as_vanilla_and_the_supervisor_write_them() {
    let dir = scratch("lists");
    fs::write(
        dir.join("whitelist.json"),
        r#"[{"uuid": "a", "name": "Alex"}, {"uuid": "b", "name": "Steve"}]"#,
    )
    .unwrap();
    assert_eq!(names(&dir, "whitelist.json"), ["Alex", "Steve"]);
    assert!(names(&dir, "ops.json").is_empty());
    fs::remove_dir_all(&dir).unwrap();

    let s = Status::parse(&json!({
        "phase": "running", "engine_uptime_seconds": 61, "crashes": 1, "last_crash": "signal: 9",
        "sample": { "rss_bytes": 800_000_000u64, "cpu_percent": 3.5, "game": {
            "tps": 20.0, "mspt": { "average": 4.2 }, "max_players": 10, "paused": false,
            "players": [{ "name": "Alex", "uuid": "u1", "ping": 12 }] } },
        "update": { "installed": "v1", "available": "v2", "busy": null, "last": "Not updated: x", "ok": false }
    }));
    assert_eq!(s.phase, "running");
    assert_eq!(s.players[0].name, "Alex");
    assert_eq!(s.players[0].ping, Some(12));
    assert_eq!(
        (s.tps, s.mspt, s.max_players),
        (Some(20.0), Some(4.2), Some(10))
    );
    assert!(!Status::stopped().running());
}

/// The port a server's `server.toml` sets, read from the file: what the busy-port problem names
/// and the announcement says.
#[test]
fn the_port_comes_from_server_toml() {
    let dir = scratch("port");
    assert_eq!(port_of(&dir), None);
    fs::write(
        dir.join("server.toml"),
        "[server]\nmotd = \"x\"\nport = 25570\n",
    )
    .unwrap();
    assert_eq!(port_of(&dir), Some(25570));
    let _ = fs::remove_dir_all(&dir);
}

/// The control API: the token goes with every call, and errors come back as the server words them.
#[test]
fn the_api_sends_the_token() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let server = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for reply in [
            r#"{"phase":"running","sample":{"game":{"players":[]}}}"#,
            r#"{"error":"the game didn't answer"}"#,
        ] {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                head.push_str(&line);
            }
            // Read the body too: closing with it unread would reset the connection.
            let length = head
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|n| n.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            let mut body = vec![0; length];
            std::io::Read::read_exact(&mut reader, &mut body).unwrap();
            seen.push(head);
            let code = if reply.contains("error") {
                "409 Conflict"
            } else {
                "200 OK"
            };
            let mut stream = stream;
            write!(
                stream,
                "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
        }
        seen
    });
    let dir = scratch("api");
    fs::create_dir_all(dir.join(".horizon")).unwrap();
    fs::write(
        dir.join(".horizon/api.json"),
        json!({ "address": address, "token": "t0k", "pid": 1 }).to_string(),
    )
    .unwrap();
    assert_eq!(status(&dir).phase, "running");
    let api = Api::open(&dir).unwrap();
    assert_eq!(
        api.command("list").unwrap_err(),
        "the game didn't answer".to_string()
    );
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with("GET /api/v1/status HTTP/1.1"),
        "{}",
        seen[0]
    );
    assert!(seen
        .iter()
        .all(|h| h.to_ascii_lowercase().contains("authorization: bearer t0k")));
    assert!(seen[1].starts_with("POST /api/v1/command"));
    fs::remove_dir_all(&dir).unwrap();
    // Nothing answers: stopped.
    assert_eq!(status(Path::new("/nonexistent")).phase, "stopped");
}

#[test]
fn deleting_a_stopped_server_moves_its_world_and_backups_to_trash() {
    let root = scratch("delete-stopped");
    let dir = root.join("server");
    let trash = root.join("trash");
    fs::create_dir_all(dir.join("world/region")).unwrap();
    fs::create_dir_all(dir.join("backups")).unwrap();
    fs::write(dir.join("server.toml"), "[server]\n").unwrap();
    fs::write(dir.join("world/region/region.mca"), b"world").unwrap();
    fs::write(dir.join("backups/backup.zip"), b"backup").unwrap();
    trash_stopped_server(&dir, |path| crate::desktop_seams::to_folder(path, &trash)).unwrap();
    assert!(!dir.exists());
    assert_eq!(
        fs::read(trash.join("server/world/region/region.mca")).unwrap(),
        b"world"
    );
    assert_eq!(
        fs::read(trash.join("server/backups/backup.zip")).unwrap(),
        b"backup"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn deleting_refuses_a_live_supervisor_even_when_its_api_is_unavailable() {
    let root = scratch("delete-running");
    fs::create_dir_all(root.join(".horizon")).unwrap();
    fs::write(root.join("server.toml"), "[server]\n").unwrap();
    let lock = fs::File::create(root.join(".horizon/lock")).unwrap();
    lock.try_lock().unwrap();
    let result = trash_stopped_server(&root, |_| panic!("must not move a running server"));
    assert!(result.unwrap_err().contains("Stop the server"));
    assert!(root.join("server.toml").exists());
    drop(lock);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn deleting_refuses_an_unrecognized_folder_and_keeps_files_on_trash_failure() {
    let root = scratch("delete-invalid");
    assert!(trash_stopped_server(&root, |_| panic!("not a server")).is_err());
    fs::write(root.join("server.toml"), "[server]\n").unwrap();
    assert!(
        trash_stopped_server(&root, |_| Err("trash unavailable".into()))
            .unwrap_err()
            .contains("trash unavailable")
    );
    assert!(root.join("server.toml").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_game_mode_comes_from_server_toml() {
    let dir = scratch("game-mode");
    assert_eq!(game_mode(&dir), None);
    fs::write(
        dir.join("server.toml"),
        "[server]\nport = 25565\nmax_players = 8\n\n[world]\nname = \"world\"\ngame_mode = \"creative\"\n",
    )
    .unwrap();
    assert_eq!(game_mode(&dir).as_deref(), Some("creative"));
    // A number is read as the line it prints.
    assert_eq!(
        file_setting(&dir, "server", "max_players").as_deref(),
        Some("8")
    );
    assert_eq!(file_setting(&dir, "server", "motd"), None);
    fs::write(dir.join("server.toml"), "[server]\nport = 25565\n").unwrap();
    assert_eq!(game_mode(&dir), None);
    let _ = fs::remove_dir_all(&dir);
}

/// What the lists say of a stopped server: how many backups its folder holds, finished ones
/// only (`horizon-server backups` lists `*.zip`).
#[test]
fn a_servers_backups_are_counted_from_its_folder() {
    let dir = scratch("backups-count");
    assert_eq!(backup_count(&dir), 0, "no backups folder yet");
    let backups = dir.join("backups");
    fs::create_dir_all(&backups).unwrap();
    for name in [
        "2026-11-24_10-00-00-auto.zip",
        "2026-11-24_10-10-00-auto.zip",
        "2026-11-24_10-15-00-my-world.zip",
        "2026-11-24_10-20-00-auto.zip.part",
        "notes.txt",
    ] {
        fs::write(backups.join(name), "x").unwrap();
    }
    fs::create_dir_all(backups.join("old.zip")).unwrap();
    assert_eq!(backup_count(&dir), 3);
    let _ = fs::remove_dir_all(&dir);
}

/// A backup goes to the trash by its file name alone: any other name, or one that could leave
/// the backups folder, is refused before anything is touched.
#[test]
fn a_backup_is_deleted_by_its_file_name_and_nothing_else() {
    let dir = scratch("delete-backup");
    fs::create_dir_all(backups_folder(&dir)).unwrap();
    let name = "2026-10-19_11-28-57-auto.zip";
    let file = backups_folder(&dir).join(name);
    fs::write(&file, "a zip").unwrap();
    let trashed: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    let trash = |path: &Path| {
        trashed.lock().unwrap().push(path.to_path_buf());
        Ok(())
    };
    let taken = || trashed.lock().unwrap().clone();
    // A name that is not a backup's, or that could leave the folder: nothing is taken.
    for bad in [
        "",
        ".zip",
        "..",
        "a/b.zip",
        r"..\x.zip",
        "notes.txt",
        ".hidden.zip",
    ] {
        assert!(delete_backup_with(&dir, bad, trash).is_err(), "{bad:?}");
    }
    assert!(taken().is_empty());
    // A backup that is already gone is an error, and nothing is taken.
    assert!(delete_backup_with(&dir, "2026-10-19_11-28-58-auto.zip", trash).is_err());
    assert!(taken().is_empty());
    delete_backup_with(&dir, name, trash).unwrap();
    assert_eq!(taken(), [file]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_new_game_mode_reaches_the_players_on_a_running_server() {
    let changes = [
        ("world.difficulty", "hard".to_string()),
        ("world.game_mode", "creative".to_string()),
    ];
    let applied = Applied {
        applied: vec!["world.difficulty".into(), "world.game_mode".into()],
        running: true,
        ..Default::default()
    };
    assert_eq!(
        mode_command(&changes, &applied).as_deref(),
        Some("gamemode creative @a")
    );
    // Stopped, the setting waits for the next start; another setting moves nobody.
    assert_eq!(
        mode_command(
            &changes,
            &Applied {
                running: false,
                ..applied.clone()
            }
        ),
        None
    );
    assert_eq!(
        mode_command(
            &changes,
            &Applied {
                applied: vec!["world.difficulty".into()],
                ..applied
            }
        ),
        None
    );
}

/// A server made before 0.6.0, whose rule kept strangers out, is opened; one already open, or
/// made since without the rule, is left alone; one that could not be opened counts for none.
#[test]
fn only_the_servers_that_keep_strangers_out_are_opened() {
    let dir = scratch("opened");
    let server = |name: &str, rule: &str| {
        let folder = dir.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("server.toml"),
            format!("[server]\nport = 25565\n{rule}"),
        )
        .unwrap();
        folder
    };
    let mut entries = vec![
        Entry {
            name: "Before".into(),
            dir: server("before", "whitelist = true\n"),
        },
        Entry {
            name: "Since".into(),
            dir: server("since", "whitelist = false\n"),
        },
        Entry {
            name: "No rule".into(),
            dir: server("none", ""),
        },
    ];
    let mut opened = Vec::new();
    let count = open_listed(&entries, &mut |dir| {
        opened.push(dir.to_path_buf());
        Ok(())
    });
    assert_eq!(count, 1);
    assert_eq!(opened, [entries[0].dir.clone()]);
    entries.truncate(1);
    assert_eq!(open_listed(&entries, &mut |_| Err(Problem::plain("no"))), 0);
    let _ = fs::remove_dir_all(&dir);
}
