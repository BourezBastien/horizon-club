//! What the club's administration says to every launcher, in one file every PC reads: the club
//! is locked (nobody plays, the hosted servers stop), a session is kept out of the club, a
//! session plays under a name the supervisor chose, and which key signs the orders sent to the
//! launchers that host servers ([`crate::agent`]). The file is `club-admin.json` at the root of
//! the club (`docs/school-edition/admin.md`).
//!
//! Students read the club's folder, so the file says no login: a session is known there by an
//! identifier ([`identifier`]), the hash of its login with a salt.
use crate::i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The file's name at the root of the club.
pub const FILE: &str = "club-admin.json";

/// What the administration says, as the file holds it. Every field may be missing: a file of an
/// earlier version reads all the same.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// 1.
    pub version: u32,
    /// Drawn at the first set-up, in hexadecimal: session identifiers are hashes with it.
    pub salt: String,
    /// The public half of the key the administration signs its orders with, in hexadecimal.
    pub key: String,
    /// Nobody plays, and the hosted servers stop, until the administration opens the club again.
    pub locked: bool,
    /// The same, by the supervisor's own hand (« Tout arrêter »): the application's code opens the
    /// club again, where [`State::locked`] asks for the master code's too.
    pub stopped: bool,
    /// The sessions kept out of the club, by identifier.
    pub excluded: Vec<String>,
    /// The name a session plays under, whatever its login says, by identifier.
    pub names: BTreeMap<String, String>,
}

impl State {
    /// The file of the club at `root`: `None` when the club has none (its administration was
    /// never set up, and nothing is asked of anyone). Why when it cannot be read or understood:
    /// a launcher then keeps what it knew, and says nothing.
    pub fn read(root: &Path) -> Result<Option<State>, String> {
        let path = root.join(FILE);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let state: State = serde_json::from_str(&text).map_err(|e| {
            trf(
                "{file} cannot be understood: {error}",
                &[
                    ("file", &path.display().to_string()),
                    ("error", &e.to_string()),
                ],
            )
        })?;
        Ok(Some(state))
    }

    /// The file of the club at `root`, replaced whole: written beside itself, then renamed over
    /// itself, so that no launcher reads a half of it.
    pub fn write(&self, root: &Path) -> Result<(), String> {
        let path = root.join(FILE);
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let part = path.with_extension("part");
        fs::write(&part, text.as_bytes()).map_err(|e| format!("{}: {e}", part.display()))?;
        fs::rename(&part, &path).map_err(|e| {
            let _ = fs::remove_file(&part);
            trf(
                "{file} could not be replaced ({error}): the club keeps what it was told before.",
                &[
                    ("file", &path.display().to_string()),
                    ("error", &e.to_string()),
                ],
            )
        })
    }

    /// The identifier of a session in the club: the same on every PC, and nothing a student
    /// reads as a login.
    pub fn id(&self, login: &str) -> String {
        match decode(&self.salt) {
            Some(salt) => identifier(&salt, login),
            None => identifier(&[], login),
        }
    }

    /// Whether the session of `id` is kept out of the club.
    pub fn excludes(&self, id: &str) -> bool {
        self.excluded.iter().any(|kept| kept == id)
    }

    /// The name the supervisor chose for the session of `id`, when they chose one.
    pub fn imposes(&self, id: &str) -> Option<&str> {
        self.names.get(id).map(String::as_str)
    }
}

/// Why a session plays nothing, as the club's administration says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The club is locked: nobody plays.
    Locked,
    /// The session is kept out of the club.
    KeptOut,
}

impl Refusal {
    /// Said to the student, in the launcher's language.
    pub fn message(self) -> String {
        match self {
            Self::Locked => {
                tr("The club is closed by its supervisor: nobody plays until it is opened again.")
            }
            Self::KeptOut => {
                tr("This session is not allowed in the club anymore. See the club's supervisor.")
            }
        }
        .to_string()
    }

    /// The few words the window's Play page names it by.
    pub fn rail(self) -> &'static str {
        match self {
            Self::Locked => "The club is closed",
            Self::KeptOut => "Not allowed in the club",
        }
    }
}

/// What the file says of a session: why it plays nothing, or nothing.
pub fn refusal_in(state: &State, login: &str) -> Option<Refusal> {
    if state.locked || state.stopped {
        Some(Refusal::Locked)
    } else if state.excludes(&state.id(login)) {
        Some(Refusal::KeptOut)
    } else {
        None
    }
}

/// How often the file is read again while a launcher is open.
const EVERY: Duration = Duration::from_secs(5);

/// What the last reading found, and when. Kept when the file cannot be read: a moment without
/// the share changes nothing for the students.
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

struct Known {
    state: Option<State>,
    at: Instant,
}

static WATCHING: OnceLock<std::thread::JoinHandle<()>> = OnceLock::new();
/// What [`said`] counts.
static SAID: AtomicU64 = AtomicU64::new(0);

/// Reads the file now. What it says replaces what was known, when it can be read; whether what
/// is known changed.
pub fn refresh() -> bool {
    let read = if crate::club::has_root() {
        State::read(&crate::club::root())
    } else {
        Ok(None)
    };
    let mut known = KNOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let state = read.unwrap_or_else(|_| known.as_ref().and_then(|known| known.state.clone()));
    let changed = known.as_ref().is_none_or(|before| before.state != state);
    *known = Some(Known {
        state,
        at: Instant::now(),
    });
    if changed {
        SAID.fetch_add(1, Ordering::Relaxed);
    }
    changed
}

/// What is known of the file, read again first when that was done more than [`EVERY`] ago.
fn known<T>(with: impl FnOnce(Option<&State>) -> T) -> T {
    let stale = KNOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_none_or(|known| known.at.elapsed() > EVERY);
    if stale {
        refresh();
    }
    with(
        KNOWN
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .and_then(|known| known.state.as_ref()),
    )
}

/// What the club's administration says, as far as this launcher knows: what was read at most
/// [`EVERY`] ago, else read now. `None` when the club has no file.
pub fn current() -> Option<State> {
    known(|state| state.cloned())
}

/// Reads the file again every [`EVERY`] on a thread of its own, from the first call on: a club
/// its administration locks is closed to this launcher while it is open.
pub fn watch() {
    WATCHING.get_or_init(|| {
        std::thread::spawn(|| loop {
            refresh();
            std::thread::sleep(EVERY);
        })
    });
}

/// How many times what is known of the file changed since this program started: a window that
/// follows what the administration says reads it again when this moves.
pub fn said() -> u64 {
    SAID.load(Ordering::Relaxed)
}

/// Why the session of this launcher plays nothing, as far as it knows: `None` when it may.
pub fn refusal() -> Option<Refusal> {
    let login = crate::identity::login()?;
    known(|state| state.and_then(|state| refusal_in(state, &login)))
}

/// A session's identifier: SHA-256 of the salt, then of its login in lower case, in hexadecimal.
pub fn identifier(salt: &[u8], login: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(salt);
    hash.update(login.to_lowercase().as_bytes());
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `name` is a name the game takes: 3 to 16 letters, digits or `_`.
pub fn is_name(name: &str) -> bool {
    (3..=16).contains(&name.chars().count())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A text in hexadecimal, lowercase, as bytes.
pub fn decode(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) || !hex.is_ascii() {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect()
}

/// Bytes as lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn club() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("online")).unwrap();
        root
    }

    /// A club without the file asks nothing of anyone; once written, every launcher reads the
    /// same thing, and a half of it is never read.
    #[test]
    fn a_club_without_a_file_is_not_administered_and_one_with_it_is_read_whole() {
        let root = club();
        assert_eq!(State::read(root.path()).unwrap(), None);
        let state = State {
            version: 1,
            salt: "00ff".into(),
            key: "ab".into(),
            locked: true,
            stopped: true,
            excluded: vec!["one".into()],
            names: BTreeMap::from([("two".into(), "Marie_D".into())]),
        };
        state.write(root.path()).unwrap();
        assert_eq!(State::read(root.path()).unwrap(), Some(state.clone()));
        // The file beside itself is gone, and the file says no more than its fields.
        assert!(!root.path().join("club-admin.part").exists());
        assert!(fs::read_to_string(root.path().join(FILE))
            .unwrap()
            .contains("\"locked\": true"));
        // What cannot be understood is said, not taken for an open club.
        fs::write(root.path().join(FILE), "{").unwrap();
        assert!(State::read(root.path())
            .unwrap_err()
            .contains("cannot be understood"));
    }

    /// A file with fields missing reads as one that says nothing of them.
    #[test]
    fn a_file_with_nothing_of_a_field_reads_it_as_absent() {
        let root = club();
        fs::write(root.path().join(FILE), r#"{"version": 1, "locked": true}"#).unwrap();
        let state = State::read(root.path()).unwrap().unwrap();
        assert!(state.locked);
        assert!(!state.excludes("one"));
        assert_eq!(state.imposes("two"), None);
    }

    /// A session is known by an identifier that says no login: the same for the same login
    /// whatever its case, another for another salt, and another for another login.
    #[test]
    fn a_session_is_known_by_an_identifier_and_not_by_its_login() {
        let state = State {
            salt: hex(b"a salt drawn once"),
            ..Default::default()
        };
        let id = state.id("Dupont.Marie");
        assert_eq!(id.len(), 64);
        assert_eq!(id, state.id("dupont.marie"));
        assert_ne!(id, state.id("durand.marie"));
        assert_ne!(id, identifier(b"another salt", "dupont.marie"));
        assert!(!id.to_lowercase().contains("dupont"));
        assert_eq!(decode("00ff10").unwrap(), [0x00, 0xff, 0x10]);
        assert_eq!(decode("0"), None);
        assert_eq!(decode("zz"), None);
        assert_eq!(decode("0z"), None);
    }

    /// A locked club lets nobody play; a session kept out is kept out whatever the case of its
    /// login; the others play.
    #[test]
    fn a_locked_club_lets_nobody_play_and_a_kept_out_session_plays_no_longer() {
        let mut state = State {
            salt: hex(b"a salt"),
            ..Default::default()
        };
        assert_eq!(refusal_in(&state, "dupont.marie"), None);
        state.excluded.push(state.id("Dupont.Marie"));
        assert_eq!(refusal_in(&state, "dupont.marie"), Some(Refusal::KeptOut));
        assert_eq!(refusal_in(&state, "durand.marie"), None);
        state.locked = true;
        assert_eq!(refusal_in(&state, "durand.marie"), Some(Refusal::Locked));
        // Stopped by the supervisor's own hand: the same for the students.
        state.locked = false;
        state.stopped = true;
        assert_eq!(refusal_in(&state, "durand.marie"), Some(Refusal::Locked));
        state.stopped = false;
        assert_eq!(refusal_in(&state, "durand.marie"), None);
        for (refusal, said) in [
            (
                Refusal::Locked,
                "The club is closed by its supervisor: nobody plays until it is opened again.",
            ),
            (
                Refusal::KeptOut,
                "This session is not allowed in the club anymore. See the club's supervisor.",
            ),
        ] {
            assert_eq!(
                refusal.message(),
                crate::i18n::tr_in(crate::i18n::current(), said)
            );
        }
    }

    /// Only a name the game takes can be imposed.
    #[test]
    fn only_a_name_of_the_game_is_imposed() {
        for good in ["Marie", "marie_d", "Li_D", "A1b2C3d4E5f6G7h8"] {
            assert!(is_name(good), "{good}");
        }
        for bad in [
            "",
            "ab",
            "Marie Dupont",
            "marie-d",
            "é",
            "A1b2C3d4E5f6G7h89",
        ] {
            assert!(!is_name(bad), "{bad}");
        }
    }
}
