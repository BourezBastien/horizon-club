//! Two students on one computer, for a try of what the club does with its servers: one hosts a
//! server the way the launcher's window does, another finds it, asks it who is on, and joins it
//! with the game. Nothing of it needs a window: the game runs off the screen.
//!
//! Run it twice, with the club's folder and folders of each student's own, under two names:
//!
//! ```text
//! HORIZON_CLUB_ROOT=<club> HORIZON_LAUNCHER_HOME=<a> HORIZON_HOME=<a\game> USERNAME=Alice \
//!     cargo run --manifest-path launcher/Cargo.toml --example room_probe -- host "Mon serveur"
//! HORIZON_CLUB_ROOT=<club> HORIZON_LAUNCHER_HOME=<b> HORIZON_HOME=<b\game> USERNAME=Bob \
//!     cargo run --manifest-path launcher/Cargo.toml --example room_probe -- join
//! ```
//!
//! `host` ends once another player has been on its server for a while, or when the file
//! `HORIZON_ROOM_STOP` names is there; `join` ends once the game has been in the server for a
//! while. Each says what it saw, a fact a line, and ends with `OK` or `FAILED: …`.
//! `HORIZON_TEST_LOOPBACK=1` keeps the server on this computer's loopback alone.
//!
//! `old <name>` makes a server as the launcher made them before 0.6.0, for its maker alone, and
//! `host <name>` then hosts that one instead of making another; `open` does what the window does
//! the first time its Servers page shows since 0.6.0: it opens such servers to the club, once.
//! So, under the maker's name: `old "Mon serveur"`, then `open` or not, then `host "Mon serveur"`;
//! and under another's: `join`, refused before `open`, let in after.
use horizon_launcher::{
    backend, club, config, i18n, identity, online, server_list, server_status, servers,
};
use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long a student stays in the server before the try ends.
const STAY: Duration = Duration::from_secs(8);
/// How long the host waits for its server, and the other for the announcement.
const PATIENCE: Duration = Duration::from_secs(180);

fn main() {
    i18n::set(i18n::Language::French);
    let said = match std::env::args().nth(1).as_deref() {
        Some("host") => std::env::args()
            .nth(2)
            .ok_or_else(|| "the server's name".to_string())
            .and_then(|name| host(&name)),
        Some("old") => std::env::args()
            .nth(2)
            .ok_or_else(|| "the server's name".to_string())
            .and_then(|name| old(&name)),
        Some("open") => open(),
        Some("join") => join(),
        _ => Err("host <name>, old <name>, open, or join".to_string()),
    };
    let _ = std::io::stdout().flush();
    match said {
        Ok(()) => println!("OK"),
        Err(why) => {
            println!("FAILED: {why}");
            std::process::exit(1);
        }
    }
}

/// Who plays: their name from the Windows session, as the window finds it.
fn player() -> Result<String, String> {
    let shared = config::Config::read(&club::root())
        .map(|config| config.club.shared_accounts)
        .unwrap_or_default();
    identity::player(&shared).map_err(|e| e.message())
}

/// The club's game build, the newest, ready to host.
fn build() -> Result<String, String> {
    let tag = backend::installed()
        .into_iter()
        .next()
        .ok_or("no game build in the club's folder")?;
    servers::can_host(&tag)?;
    Ok(tag)
}

fn stop_asked() -> bool {
    std::env::var_os("HORIZON_ROOM_STOP").is_some_and(|file| std::path::Path::new(&file).is_file())
}

/// Whether a listed server lets only its maker and their friends in, as `horizon-server` says.
fn alone(tag: &str, dir: &std::path::Path) -> Option<bool> {
    servers::config(tag, dir)?
        .get("server")?
        .get("whitelist")?
        .as_bool()
}

/// A server as the launcher made them before 0.6.0: for its maker and their friends alone.
fn old(name: &str) -> Result<(), String> {
    let player = player()?;
    let config = config::Config::read(&club::root()).map_err(|e| e.to_string())?;
    let tag = build()?;
    let spec = servers::NewServer {
        name: name.to_owned(),
        friends_only: true,
        players: vec![player.clone()],
        ..Default::default()
    };
    let entry = servers::create(&spec, &tag, &config.hosting, &|line| {
        println!("old: {line}")
    })
    .map_err(|problem| problem.message)?;
    let shut = alone(&tag, &entry.dir).ok_or("the server's rule")?;
    println!("CREATED \"{}\" for its maker alone: {shut}", entry.name);
    if !shut {
        return Err("the server was not made as before 0.6.0".to_string());
    }
    Ok(())
}

/// What the window does the first time its Servers page shows since 0.6.0: the servers made
/// before open to the club, once.
fn open() -> Result<(), String> {
    let tag = build()?;
    for (when, again) in [("BEFORE", false), ("AFTER", true)] {
        if again {
            println!("OPENED {}", servers::open_made_before(&tag));
        }
        for entry in servers::list() {
            println!(
                "{when} \"{}\": for its maker alone: {}",
                entry.name,
                alone(&tag, &entry.dir).unwrap_or(false)
            );
        }
    }
    println!("OPENED AGAIN {}", servers::open_made_before(&tag));
    Ok(())
}

fn host(name: &str) -> Result<(), String> {
    let player = player()?;
    // What the launcher's window does from its start (`launcher_setup`): it follows what the
    // club's administration says and obeys its signed orders, and says who is at this computer.
    // For a try of the administration's window (`HORIZON_ADMIN_TRY=console` there).
    horizon_launcher::club_state::watch();
    horizon_launcher::agent::watch();
    let person = online::Person {
        name: player.clone(),
        computer: online::computer(),
        id: horizon_launcher::club_state::current()
            .zip(horizon_launcher::identity::login())
            .map_or(String::new(), |(state, login)| state.id(&login)),
        at: server_list::now(),
    };
    let tag = build()?;
    // A listed server of that name is hosted again (one `old` made); otherwise one is made,
    // open to the club.
    let entry = match servers::list().into_iter().find(|e| e.name == name) {
        Some(entry) => entry,
        None => {
            let config = config::Config::read(&club::root()).map_err(|e| e.to_string())?;
            let spec = servers::NewServer {
                name: name.to_owned(),
                ..Default::default()
            };
            let clock = Instant::now();
            let entry = servers::create(&spec, &tag, &config.hosting, &|line| {
                println!("host: {line}")
            })
            .map_err(|problem| problem.message)?;
            println!(
                "CREATED in {} s, open to the club: {}",
                clock.elapsed().as_secs(),
                !spec.friends_only
            );
            entry
        }
    };
    println!(
        "HOSTING \"{}\" for its maker alone: {}",
        entry.name,
        alone(&tag, &entry.dir).unwrap_or(false)
    );
    // What the window does before a server runs (`servers::prepare_run`): its operators are no
    // more than the club lets a student be, and its players are known by today's names.
    servers::prepare_run(&tag, &entry.dir);
    let port = servers::port_of(&entry.dir).ok_or("the server's port")?;
    // With `HORIZON_TEST_LOOPBACK=1` the server listens on this computer alone
    // (`servers::free_port`), and says so.
    let host = if std::env::var_os("HORIZON_TEST_LOOPBACK").is_some_and(|set| set == "1") {
        "127.0.0.1".parse().ok()
    } else {
        servers::lan_address()
    };
    let address = format!(
        "{}:{port}",
        host.ok_or("this computer's address on the network")?
    );
    // Started as the window starts it: on a thread, since the supervisor takes its time.
    let (for_start, dir) = (tag.clone(), entry.dir.clone());
    let starter = std::thread::spawn(move || {
        servers::run_managed(&for_start, &dir, &["start"], &|line| {
            println!("host: {line}")
        })
        .map_err(|problem| problem.message)
    });
    let clock = Instant::now();
    let mut announced = Instant::now() - Duration::from_secs(3600);
    let mut up: Option<Instant> = None;
    let mut joined: Option<(String, Instant)> = None;
    while joined.as_ref().is_none_or(|(_, at)| at.elapsed() < STAY) {
        if stop_asked() {
            println!("STOP asked");
            break;
        }
        if up.is_none() && clock.elapsed() > PATIENCE {
            return Err(format!("the server is not running after {PATIENCE:?}"));
        }
        let status = servers::status(&entry.dir);
        if up.is_none() && status.phase == "running" {
            up = Some(Instant::now());
            println!("RUNNING at {address} after {} s", clock.elapsed().as_secs());
        }
        for who in &status.players {
            if who.name != player && joined.is_none() {
                joined = Some((who.name.clone(), Instant::now()));
                let up = up.map(|at| at.elapsed().as_secs()).unwrap_or_default();
                println!("JOINED by {} ({} s after RUNNING)", who.name, up);
            }
        }
        // Announced while it runs, as the window does every ten seconds; who is here as long
        // as the launcher would be open.
        let _ = online::write_person(&club::online_dir(), &person);
        if up.is_some() && announced.elapsed() >= Duration::from_secs(10) {
            announced = Instant::now();
            let announcement = online::Announcement {
                name: entry.name.clone(),
                owner: player.clone(),
                host: address.split(':').next().unwrap_or_default().to_owned(),
                port,
                at: server_list::now(),
            };
            // Said and gone on: the other student then says that nothing is announced.
            if let Err(why) = online::write(&club::online_dir(), &announcement) {
                println!("the announcement: {why}");
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let _ = online::remove(&club::online_dir());
    let _ = online::remove_person(&club::online_dir(), &player);
    let stopped = servers::run(&tag, &entry.dir, &["stop"])
        .map(|_| ())
        .map_err(|p| p.message);
    if !starter.is_finished() {
        println!("the supervisor's start is still attached");
    } else if let Err(why) = starter
        .join()
        .map_err(|_| "the start's thread panicked".to_string())?
    {
        println!("the start: {why}");
    }
    stopped.map_err(|why| format!("the stop: {why}"))?;
    match joined {
        Some(_) => Ok(()),
        None => Err("nobody came".to_string()),
    }
}

fn join() -> Result<(), String> {
    let player = player()?;
    let tag = build()?;
    let clock = Instant::now();
    let (found, after) = loop {
        if let Some(found) = online::list(&club::online_dir()).into_iter().next() {
            break (found, clock.elapsed());
        }
        if clock.elapsed() > PATIENCE {
            return Err("no server is announced".to_string());
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let address = found.address();
    println!(
        "FOUND \"{}\" by {} at {address} after {} s",
        found.name,
        found.owner,
        after.as_secs()
    );
    let mut pinged = false;
    while !pinged {
        pinged = match server_status::players(&address, server_status::TIMEOUT) {
            Ok(players) => {
                println!(
                    "PING {} of {} on it, after {} s",
                    players.online,
                    players.max,
                    clock.elapsed().as_secs()
                );
                true
            }
            Err(why) if clock.elapsed() > after + PATIENCE / 2 => {
                return Err(format!("the server answers nothing: {why}"));
            }
            Err(_) => false,
        };
        if !pinged {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    // The game as Join starts it, off the screen.
    let mut command = backend::client_command(&tag, &player, &club::managed_file());
    command.arg("--server").arg(&address).arg("--offscreen");
    let (tx, lines) = mpsc::channel();
    let game = backend::spawn(backend::prepare_command(command)?, tx)?;
    // The game is stopped however this ends: kept out, it stays on the server's refusal, and
    // holds its slot's program.
    let stayed = stayed(&lines, clock, &player, &address);
    game.kill();
    let _ = game.child.lock().unwrap().wait();
    stayed
}

/// Waits until the game has been in the server for a while: what it saw, or why it never did.
fn stayed(
    lines: &mpsc::Receiver<backend::Msg>,
    clock: Instant,
    player: &str,
    address: &str,
) -> Result<(), String> {
    let mut inside: Option<Instant> = None;
    let mut gone = false;
    while inside.as_ref().is_none_or(|at| at.elapsed() < STAY) {
        if clock.elapsed() > PATIENCE {
            return Err("the game did not get in".to_string());
        }
        while let Ok(message) = lines.try_recv() {
            match message {
                backend::Msg::Line(line) => {
                    let line = line.trim_end().to_owned();
                    if line.contains("joined")
                        || line.contains("logged in")
                        || line.contains("left")
                    {
                        println!("game: {line}");
                    }
                }
                backend::Msg::Exit(ended) => {
                    gone = true;
                    println!("game ended: {:?}", ended.err());
                }
                _ => {}
            }
        }
        if gone {
            return Err("the game ended before it got in".to_string());
        }
        if let Ok(players) = server_status::players(address, server_status::TIMEOUT) {
            if players.online >= 1 && inside.is_none() {
                inside = Some(Instant::now());
                println!(
                    "IN the server as {player} after {} s ({} on it)",
                    clock.elapsed().as_secs(),
                    players.online
                );
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}
