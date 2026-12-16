//! The hosted servers announced in `<root>\online\` (docs/school-edition/launcher-target.md,
//! section 6), and who has the launcher open (`online\people\`). The launcher that hosts a
//! server writes `online\<COMPUTERNAME>.json` again every ten seconds while it runs and deletes
//! it when it stops; every launcher lists the announcements that are still being written, so a
//! host that died takes its server off the list by itself. Whether one is, each launcher tells
//! by its own clock ([`Watch`]): the computers of a club do not share one, and by theirs a
//! server hosted on a computer whose clock runs a minute behind was never listed, while one
//! whose clock runs ahead stayed for ever. While a launcher is open it says as much the same
//! way: the cards a student picks friends from are the people whose launchers are open, not the
//! college's two hundred computers.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// How long an announcement counts after its host last wrote it again: its host writes it
/// three times over before then.
pub const FRESH: Duration = Duration::from_secs(45);

/// One hosted server, as its host announces it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Announcement {
    /// The server's name, as the Servers page gave it.
    pub name: String,
    /// Who hosts it: their player name.
    pub owner: String,
    /// The host's address on the network the club's servers are on.
    pub host: String,
    pub port: u16,
    /// When the host wrote the announcement: seconds since the Unix epoch, by its own clock.
    pub at: u64,
}

impl Announcement {
    /// The announcement as its file holds it: one JSON line, the spec's fields in its order and
    /// its spacing, the strings escaped as JSON escapes them.
    pub fn text(&self) -> String {
        let string = |value: &str| serde_json::Value::String(value.to_string()).to_string();
        format!(
            "{{\"name\": {}, \"owner\": {}, \"host\": {}, \"port\": {}, \"at\": {}}}",
            string(&self.name),
            string(&self.owner),
            string(&self.host),
            self.port,
            self.at
        )
    }

    /// Where the game finds the server: `host:port` (`[host]:port` for an IPv6 address).
    pub fn address(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// What a launcher has read of a folder of `online\` so far, by file: the text it read last,
/// and when that text was first read. A file counts from the moment its text changed, for
/// [`FRESH`]: its host writes it again every ten seconds while it lives, and no more when it
/// is gone. Nothing here asks what time it is anywhere else.
#[derive(Default)]
pub struct Watch {
    read: HashMap<PathBuf, (String, Instant)>,
}

impl Watch {
    /// Whether what `path` holds now still counts at `clock`: the same text as last time
    /// counts for as long as [`FRESH`] has not passed since it was first read; a text not read
    /// before counts from now.
    fn live(&mut self, path: &Path, text: &str, clock: Instant) -> bool {
        match self.read.get_mut(path) {
            Some((last, since)) if *last == text => clock.duration_since(*since) < FRESH,
            _ => {
                self.read
                    .insert(path.to_path_buf(), (text.to_owned(), clock));
                true
            }
        }
    }

    /// Forgets what was read of the files of `dir` that are no longer there.
    fn forget(&mut self, dir: &Path, there: &[PathBuf]) {
        self.read
            .retain(|path, _| path.parent() != Some(dir) || there.contains(path));
    }
}

/// A launcher's own watch of the announced servers, and of who has the launcher open: the
/// window's thread and the servers' page read each.
fn watch_of(slot: &OnceLock<Mutex<Watch>>) -> std::sync::MutexGuard<'_, Watch> {
    slot.get_or_init(|| Mutex::new(Watch::default()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The `*.json` files of `dir`, with their text when it could be read.
fn json_files(dir: &Path) -> impl Iterator<Item = (PathBuf, Option<String>)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .map(|path| (path.clone(), std::fs::read_to_string(path).ok()))
}

/// The file a computer's announcement has in `online\`: the computer's name, made of characters
/// a file name takes, with `.json` after it. One file per computer, so one hosted server is
/// announced from each.
pub fn file_name(computer: &str) -> String {
    let clean: String = computer
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean = if clean.is_empty() {
        "pc".to_string()
    } else {
        clean
    };
    format!("{clean}.json")
}

/// This computer's name, as Windows sessions know it (`COMPUTERNAME`).
pub fn computer() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
}

/// Where a computer's announcement goes: `online\<COMPUTERNAME>.json`.
pub fn file(dir: &Path) -> PathBuf {
    dir.join(file_name(&computer()))
}

/// Writes the announcement whole: a temporary file beside, flushed, then renamed into place, so
/// another launcher never reads half of one. The folder is the supervisor's to make: a student
/// who cannot write there is not hosting for the club, which the caller says once.
pub fn write(dir: &Path, announcement: &Announcement) -> Result<(), String> {
    write_whole(&file(dir), &announcement.text())
}

/// [`write`], for any JSON file given: a temporary file beside, flushed, then renamed into place.
pub(crate) fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let partial = path.with_extension("json.tmp");
    let mut file =
        std::fs::File::create(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("{}: {e}", partial.display()))?;
    drop(file);
    std::fs::rename(&partial, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Takes this computer's announcement away: nothing left to join once its server has stopped.
/// A file that is already gone is gone.
pub fn remove(dir: &Path) -> Result<(), String> {
    remove_at(&file(dir))
}

/// [`remove`], for a file given.
fn remove_at(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}", e)),
    }
}

// ----- Who has the launcher open -----------------------------------------------------------------

/// The folder in `online\` where each launcher says who is at its computer.
pub const PEOPLE: &str = "people";

/// Someone with the launcher open, as their launcher says so.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Person {
    /// Their player name.
    pub name: String,
    /// The computer their launcher runs on, as [`computer`] names it. A launcher of before it
    /// wrote it says nothing.
    #[serde(default)]
    pub computer: String,
    /// The identifier of their session in the club (`club_state::State::id`): what the
    /// administration keeps out of the club, or names. A hash of the login: nothing a student
    /// reads as one. A launcher of before it wrote it, or a club without the file, says nothing.
    #[serde(default)]
    pub id: String,
    /// When their launcher wrote it: seconds since the Unix epoch, by its own clock.
    pub at: u64,
}

impl Person {
    /// The line its file holds, as [`Announcement::text`] writes its own.
    pub fn text(&self) -> String {
        let name = serde_json::Value::String(self.name.clone()).to_string();
        let computer = serde_json::Value::String(self.computer.clone()).to_string();
        let id = serde_json::Value::String(self.id.clone()).to_string();
        format!(
            "{{\"name\": {name}, \"computer\": {computer}, \"id\": {id}, \"at\": {}}}",
            self.at
        )
    }
}

/// Where the launchers say who is at their computer: `online\people\`.
pub fn people_dir(dir: &Path) -> PathBuf {
    dir.join(PEOPLE)
}

/// The file that says `name` has the launcher open: named for them, as a name is letters, digits
/// and underscores. None for a name that is not one: a file of it could not be read back.
pub fn person_file(dir: &Path, name: &str) -> Option<PathBuf> {
    crate::friends::valid_name(name).then(|| people_dir(dir).join(format!("{name}.json")))
}

/// Says that `person` has the launcher open, again every ten seconds while it runs. The folder
/// is made if the supervisor's layout doesn't hold it yet.
pub fn write_person(dir: &Path, person: &Person) -> Result<(), String> {
    let path = person_file(dir, &person.name).ok_or("not a player's name")?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    write_whole(&path, &person.text())
}

/// Takes away that `name` has the launcher open. A file that is already gone is gone.
pub fn remove_person(dir: &Path, name: &str) -> Result<(), String> {
    match person_file(dir, name) {
        Some(path) => remove_at(&path),
        None => Ok(()),
    }
}

/// The person in a file's text. None for a broken one: not JSON, a field missing or of another
/// kind, or a name Minecraft would not take. The folder is every student's to write, and a name
/// read here is written into commands: one that is not a name is not read.
pub fn parse_person(text: &str) -> Option<Person> {
    let person: Person = serde_json::from_str(text).ok()?;
    crate::friends::valid_name(&person.name).then_some(person)
}

/// Who else has the launcher open: the people whose files in `dir`'s `people` folder are still
/// being written ([`Watch`]), by name, without `mine` (this launcher's own player, whose file it
/// wrote). A file that is broken or cannot be read is skipped, as one that stopped.
pub fn people(dir: &Path, mine: &str) -> Vec<Person> {
    static PEOPLE: OnceLock<Mutex<Watch>> = OnceLock::new();
    present(&mut watch_of(&PEOPLE), dir, mine, Instant::now())
}

fn present(watch: &mut Watch, dir: &Path, mine: &str, clock: Instant) -> Vec<Person> {
    let folder = people_dir(dir);
    let mut found = Vec::new();
    let mut there = Vec::new();
    for (path, text) in json_files(&folder) {
        there.push(path.clone());
        let Some(text) = text else { continue };
        if let Some(person) = parse_person(&text) {
            if watch.live(&path, &text, clock) && person.name != mine {
                found.push(person);
            }
        }
    }
    watch.forget(&folder, &there);
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup_by(|a, b| a.name == b.name);
    found
}

/// The announcement in a file's text. None for a broken one: not JSON, a field missing or of
/// another kind, a server with no name or no port, or a host that is not [`local`].
pub fn parse(text: &str) -> Option<Announcement> {
    let announcement: Announcement = serde_json::from_str(text).ok()?;
    (announcement.port != 0 && !announcement.name.trim().is_empty() && local(&announcement.host))
        .then_some(announcement)
}

/// Whether `host` is an address of the local network, written as one: a private address (RFC 1918,
/// RFC 4193), a loopback or a link-local one, nowhere else. The folder is every student's to
/// write, and every launcher joins what it finds there and asks it who is on: an announcement
/// naming any other host would send the whole club there.
pub fn local(host: &str) -> bool {
    match host.trim().parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        Ok(std::net::IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
            Some(v4) => local(&v4.to_string()),
            None => v6.is_unique_local() || v6.is_loopback() || v6.is_unicast_link_local(),
        },
        Err(_) => false,
    }
}

/// The servers announced in `dir`, each in a `*.json` file: those still being written
/// ([`Watch`]), by name then address. A file that is broken or cannot be read is skipped, as one
/// that stopped.
pub fn list(dir: &Path) -> Vec<Announcement> {
    static ANNOUNCED: OnceLock<Mutex<Watch>> = OnceLock::new();
    listed(&mut watch_of(&ANNOUNCED), dir, Instant::now())
}

fn listed(watch: &mut Watch, dir: &Path, clock: Instant) -> Vec<Announcement> {
    let mut found = Vec::new();
    let mut there = Vec::new();
    for (path, text) in json_files(dir) {
        there.push(path.clone());
        let Some(text) = text else { continue };
        if let Some(announcement) = parse(&text) {
            if watch.live(&path, &text, clock) {
                found.push(announcement);
            }
        }
    }
    watch.forget(dir, &there);
    found.sort_by(|a, b| (&a.name, &a.host, a.port).cmp(&(&b.name, &b.host, b.port)));
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The announcement of the spec (docs/school-edition/launcher-target.md, section 6).
    const SPEC: &str = r#"{"name": "Monde de Jdupont", "owner": "Jdupont", "host": "192.168.10.42", "port": 25565, "at": 1763800000}"#;
    const AT: u64 = 1763800000;

    #[test]
    fn an_announcement_reads_as_the_spec_writes_it() {
        let announcement = parse(SPEC).unwrap();
        assert_eq!(
            announcement,
            Announcement {
                name: "Monde de Jdupont".into(),
                owner: "Jdupont".into(),
                host: "192.168.10.42".into(),
                port: 25565,
                at: AT,
            }
        );
        assert_eq!(announcement.address(), "192.168.10.42:25565");
        // An IPv6 host is bracketed, as an address has to be.
        let six = Announcement {
            host: "fe80::1".into(),
            ..announcement.clone()
        };
        assert_eq!(six.address(), "[fe80::1]:25565");
    }

    /// The writer's half of the spec: what a host writes is what every launcher reads, one JSON
    /// line with the same fields in the same order.
    #[test]
    fn an_announcement_writes_as_the_spec_writes_it() {
        let announcement = Announcement {
            name: "Monde de Jdupont".into(),
            owner: "Jdupont".into(),
            host: "192.168.10.42".into(),
            port: 25565,
            at: AT,
        };
        assert_eq!(announcement.text(), SPEC);
        // The file round-trips: what `write` puts in `parse` reads back.
        assert_eq!(parse(&announcement.text()), Some(announcement));
    }

    /// One file per computer, named for it: the share takes only file-name characters.
    #[test]
    fn the_announcements_file_is_named_for_the_computer() {
        assert_eq!(file_name("PC-INFO-04"), "PC-INFO-04.json");
        assert_eq!(file_name(" pc-arts "), "pc-arts.json");
        // A name the share could not hold is made into one it can.
        assert_eq!(file_name("PC Info/3"), "PC-Info-3.json");
        assert_eq!(file_name(""), "pc.json");
        assert_eq!(file_name("  "), "pc.json");
    }

    /// A server counts from the moment its announcement is read, and for as long as its host
    /// writes it again: by the reader's own clock, whatever the host's is. One whose host
    /// stopped is off the list once [`FRESH`] has passed.
    #[test]
    fn an_announcement_counts_while_its_host_keeps_writing_it_whatever_the_clocks() {
        let dir = std::env::temp_dir().join(format!("horizon-club-online-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let with = |name: &str, host: &str, at: u64| {
            format!(
                r#"{{"name": "{name}", "owner": "Jdupont", "host": "{host}", "port": 25565, "at": {at}}}"#
            )
        };
        // A host whose clock runs ten minutes behind this computer's, one ten minutes ahead,
        // and one that is right; a broken file, and a text file.
        for (file, text) in [
            ("PC-ARTS.json", with("Monde de Zed", "10.0.0.3", AT - 600)),
            (
                "PC-MATHS.json",
                with("Monde de Alice", "10.0.0.1", AT + 600),
            ),
            ("PC-INFO.json", with("Monde de Bob", "10.0.0.2", AT)),
            ("PC-LATIN.json", "{ not json".to_owned()),
            ("PC-SVT.txt", with("Monde de Eve", "10.0.0.5", AT)),
        ] {
            std::fs::write(dir.join(file), text).unwrap();
        }
        let mut watch = Watch::default();
        let start = Instant::now();
        let names = |watch: &mut Watch, clock: Instant| -> Vec<String> {
            listed(watch, &dir, clock)
                .into_iter()
                .map(|a| a.name)
                .collect()
        };
        let (alice, bob, zed) = ("Monde de Alice", "Monde de Bob", "Monde de Zed");
        // The three count at once, whatever their clocks say; the broken file and the text file
        // are left out.
        assert_eq!(names(&mut watch, start), [alice, bob, zed]);
        // 44 seconds later, nobody having written again: the same three.
        assert_eq!(
            names(&mut watch, start + Duration::from_secs(44)),
            [alice, bob, zed]
        );
        // Zed's host writes again (ten seconds later by its own clock); the others' do not.
        std::fs::write(dir.join("PC-ARTS.json"), with(zed, "10.0.0.3", AT - 590)).unwrap();
        assert_eq!(names(&mut watch, start + Duration::from_secs(46)), [zed]);
        // It goes on writing every ten seconds: its server stays listed, as long as one looks.
        let mut later = start + Duration::from_secs(46);
        for tick in 1..200u64 {
            later += Duration::from_secs(10);
            std::fs::write(
                dir.join("PC-ARTS.json"),
                with(zed, "10.0.0.3", AT - 590 + tick),
            )
            .unwrap();
            assert_eq!(names(&mut watch, later), [zed]);
        }
        // Its host dies: 45 seconds after its last line, the server is off the list.
        assert_eq!(names(&mut watch, later + Duration::from_secs(44)), [zed]);
        assert!(names(&mut watch, later + Duration::from_secs(45)).is_empty());
        // No folder at all: nothing, and no error.
        assert!(listed(&mut watch, &dir.join("none"), later).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_announcement_is_skipped() {
        assert_eq!(parse("not json"), None);
        assert_eq!(parse(""), None);
        // A field missing.
        assert_eq!(
            parse(r#"{"name": "Monde", "owner": "Jdupont", "host": "192.168.10.42", "at": 1}"#),
            None
        );
        // A field of another kind.
        assert_eq!(
            parse(
                r#"{"name": "Monde", "owner": "Jdupont", "host": "192.168.10.42", "port": "25565", "at": 1}"#
            ),
            None
        );
        assert_eq!(
            parse(r#"{"name": "Monde", "owner": "Jdupont", "host": 42, "port": 25565, "at": 1}"#),
            None
        );
        assert_eq!(
            parse(
                r#"{"name": "Monde", "owner": "Jdupont", "host": "192.168.10.42", "port": 70000, "at": 1}"#
            ),
            None
        );
        // A server with no name or no port is nowhere to join.
        assert_eq!(
            parse(r#"{"name": "  ", "owner": "J", "host": "10.0.0.1", "port": 25565, "at": 1}"#),
            None
        );
        assert_eq!(
            parse(r#"{"name": "Monde", "owner": "J", "host": "10.0.0.1", "port": 0, "at": 1}"#),
            None
        );
        // A host that is not an address of the local network, written as one.
        assert_eq!(
            parse(r#"{"name": "Monde", "owner": "J", "host": "", "port": 25565, "at": 1}"#),
            None
        );
        assert_eq!(
            parse(r#"{"name": "Monde", "owner": "J", "host": "8.8.8.8", "port": 25565, "at": 1}"#),
            None
        );
        assert_eq!(
            parse(
                r#"{"name": "Monde", "owner": "J", "host": "mc.example.org", "port": 25565, "at": 1}"#
            ),
            None
        );
        // A field a newer launcher writes is not a broken file.
        assert!(parse(r#"{"name": "Monde", "owner": "J", "host": "10.0.0.1", "port": 25565, "at": 1, "world": "seed"}"#).is_some());
    }

    /// The ranges the managed game itself connects to, and the ones outside them.
    #[test]
    fn only_an_address_of_the_local_network_is_a_hosted_server() {
        for host in [
            "10.255.0.1",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.1.2",
            "127.0.0.1",
            "169.254.1.1",
            "::1",
            "fc00::1",
            "fd12:3456:789a::1",
            "fe80::1",
            "::ffff:10.1.2.3",
            "::ffff:192.168.0.1",
        ] {
            assert!(local(host), "{host}");
        }
        for (host, why) in [
            ("8.8.8.8", "the internet"),
            ("172.32.0.1", "just past 172.16/12"),
            ("172.15.255.255", "just before it"),
            ("192.169.0.1", "just past 192.168/16"),
            ("100.64.0.1", "shared address space"),
            ("2001:4860:4860::8888", "the internet, v6"),
            ("::ffff:8.8.8.8", "a v4 address through v6"),
            ("mc.example.org", "a name, not an address"),
            ("10.0.0.256", "not an address"),
            ("", "nothing"),
        ] {
            assert!(!local(host), "{host}: {why}");
        }
    }

    /// `write` puts one file in the folder, whole, and `remove` takes it away; a folder that is
    /// not there to write to is an error the caller says once, not a panic.
    #[test]
    fn the_announcement_is_written_whole_and_removed() {
        let dir =
            std::env::temp_dir().join(format!("horizon-club-online-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let announcement = Announcement {
            name: "Monde de Jdupont".into(),
            owner: "Jdupont".into(),
            host: "192.168.10.42".into(),
            port: 25565,
            at: AT,
        };
        write(&dir, &announcement).unwrap();
        let written: Vec<_> = list(&dir);
        assert_eq!(written.as_slice(), std::slice::from_ref(&announcement));
        // No temporary file is left beside it.
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
        remove(&dir).unwrap();
        assert!(list(&dir).is_empty());
        // Taking it away again is fine: already gone is gone.
        remove(&dir).unwrap();
        // A student who cannot write there (or a folder that is not there) is an error.
        assert!(write(&dir.join("none"), &announcement).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A launcher says who is at its computer in a file of its own, named for the player; the
    /// others list who else keeps saying so, by their own clock whatever the other's is.
    #[test]
    fn who_has_the_launcher_open_is_written_in_a_file_of_their_own_and_listed() {
        let dir = std::env::temp_dir().join(format!("horizon-club-people-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut watch = Watch::default();
        let start = Instant::now();
        // Nothing is there yet: nobody, and no error.
        assert!(present(&mut watch, &dir, "Jdupont", start).is_empty());
        let person = |name: &str, at: u64| Person {
            name: name.into(),
            computer: "PC-CLUB".into(),
            id: format!("{name}-identifier"),
            at,
        };
        // The folder is not laid out yet: writing makes it.
        // Alice's computer runs ten minutes behind this one's, Bob's ten minutes ahead.
        write_person(&dir, &person("Jdupont", AT)).unwrap();
        write_person(&dir, &person("Alice", AT - 600)).unwrap();
        let folder = people_dir(&dir);
        assert_eq!(
            std::fs::read_to_string(folder.join("Jdupont.json")).unwrap(),
            r#"{"name": "Jdupont", "computer": "PC-CLUB", "id": "Jdupont-identifier", "at": 1763800000}"#
        );
        assert_eq!(
            parse_person(&person("Alice", AT).text()),
            Some(person("Alice", AT))
        );
        // A launcher of before it wrote the computer and the identifier: read all the same, as
        // one that says none.
        assert_eq!(
            parse_person(r#"{"name": "Alice", "at": 1}"#),
            Some(Person {
                name: "Alice".into(),
                computer: String::new(),
                id: String::new(),
                at: 1,
            })
        );
        std::fs::write(folder.join("Bob.json"), person("Bob", AT + 600).text()).unwrap();
        std::fs::write(folder.join("Zed.json"), "{ not json").unwrap();
        // The folder is every student's to write: a name that is not one is not read, whatever
        // file holds it.
        std::fs::write(
            folder.join("Bad.json"),
            r#"{"name": "a b", "at": 1763800000}"#,
        )
        .unwrap();
        std::fs::write(folder.join("Bad2.json"), person("../x; del *.*", AT).text()).unwrap();
        // Alice and Bob, whatever their clocks; the player's own line and the broken are out.
        assert_eq!(
            present(&mut watch, &dir, "Jdupont", start),
            [person("Alice", AT - 600), person("Bob", AT + 600)]
        );
        // Another student's launcher sees the first one too, and not its own line.
        let others: Vec<String> = present(&mut watch, &dir, "Alice", start)
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(others, ["Bob", "Jdupont"]);
        // Alice's launcher writes again; Bob's and Jdupont's do not: hers is the only line left.
        write_person(&dir, &person("Alice", AT - 590)).unwrap();
        assert_eq!(
            present(&mut watch, &dir, "Jdupont", start + Duration::from_secs(46)),
            [person("Alice", AT - 590)]
        );
        assert!(
            present(&mut watch, &dir, "Alice", start + Duration::from_secs(46)).is_empty(),
            "Bob and Jdupont stopped saying so"
        );
        // A launcher that closes takes its line away; gone again is fine.
        remove_person(&dir, "Alice").unwrap();
        remove_person(&dir, "Alice").unwrap();
        assert!(
            present(&mut watch, &dir, "Jdupont", start + Duration::from_secs(46)).is_empty(),
            "Alice is gone"
        );
        // A name that is not one has no file to write or to take away.
        assert!(write_person(&dir, &person("a b", AT)).is_err());
        remove_person(&dir, "a b").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
