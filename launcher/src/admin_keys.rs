//! The administration's secrets, in `admin\keys\` of the club's folder: the secret of the
//! six-digit code ([`crate::totp`]), the master code as a hash, the key that signs the orders sent
//! to the launchers ([`crate::agent`]), and the count of codes missed. The folder is made closed
//! to the students when it is created ([`protect`]): who reads it holds the codes. The installer
//! never touches it.
//!
//! | file          | holds                                              |
//! |---------------|----------------------------------------------------|
//! | `code`        | the secret of the six-digit code, in base32         |
//! | `master`      | the master code's hash: `salt:hash`, hexadecimal    |
//! | `signing`     | the 32 bytes the orders are signed with             |
//! | `count.json`  | [`Counters`]                                       |
//! | `owner`       | the account the folder was closed for (a SID)       |
/// | `at-install`  | nothing: the installer drew the keys, and showed the master code |
use crate::i18n::{tr, trf};
use crate::totp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The folder's name under `admin\`.
pub const FOLDER: &str = "keys";
const CODE: &str = "code";
const MASTER: &str = "master";
const SIGNING: &str = "signing";
const COUNT: &str = "count.json";
const OWNER: &str = "owner";
const AT_INSTALL: &str = "at-install";

/// After how many codes missed in a row the club is locked.
pub const LIMIT: u8 = 3;

/// The system's account and the administrators', as a security descriptor writes them.
const SYSTEM: &str = "S-1-5-18";
const ADMINS: &str = "S-1-5-32-544";

/// How many codes were missed in a row: of the application's since the last good one, and of the
/// master's while the club is unlocked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counters {
    pub misses: u8,
    pub master_misses: u8,
}

impl Counters {
    /// A code of the application was missed. Whether [`LIMIT`] is reached: the club is locked
    /// then, and the count starts again.
    pub fn missed_code(&mut self) -> bool {
        self.misses = (self.misses + 1).min(LIMIT);
        self.misses >= LIMIT
    }

    /// The master code was missed. Whether [`LIMIT`] is reached: the club stays locked then,
    /// and the count starts again.
    pub fn missed_master(&mut self) -> bool {
        self.master_misses = (self.master_misses + 1).min(LIMIT);
        self.master_misses >= LIMIT
    }
}

/// What the first set-up drew, to be shown once: the secret (as a code to scan, see
/// [`totp::link`]) and the master code.
#[derive(Debug)]
pub struct First {
    pub secret: Vec<u8>,
    pub master: String,
}

/// The club's administration's secrets, in `admin\keys\` of the club at `root`.
#[derive(Clone, Debug)]
pub struct Keys {
    pub folder: PathBuf,
}

impl Keys {
    pub fn at(root: &Path) -> Keys {
        Keys {
            folder: root.join("admin").join(FOLDER),
        }
    }

    /// Whether the club's administration was set up.
    pub fn exists(&self) -> bool {
        self.folder.join(CODE).is_file()
    }

    /// Whether this session may use it: it reads the secret's file.
    pub fn readable(&self) -> bool {
        fs::read(self.folder.join(CODE)).is_ok()
    }

    /// The secret of the six-digit code.
    pub fn secret(&self) -> Result<Vec<u8>, String> {
        let text =
            fs::read_to_string(self.folder.join(CODE)).map_err(|e| self.unreadable(CODE, e))?;
        totp::unbase32(text.trim()).ok_or_else(|| self.miswritten(CODE))
    }

    /// The 32 bytes the orders are signed with.
    pub fn signing(&self) -> Result<[u8; 32], String> {
        let bytes = fs::read(self.folder.join(SIGNING)).map_err(|e| self.unreadable(SIGNING, e))?;
        bytes.try_into().map_err(|_| self.miswritten(SIGNING))
    }

    /// Whether `said` is the master code.
    pub fn accepts_master(&self, said: &str) -> bool {
        let Ok(text) = fs::read_to_string(self.folder.join(MASTER)) else {
            return false;
        };
        let Some((salt, hash)) = text.trim().split_once(':') else {
            return false;
        };
        match (totp::unhex(salt), totp::unhex(hash)) {
            (Some(salt), Some(hash)) => same(&master_hash(&salt, said.trim()), &hash),
            _ => false,
        }
    }

    /// The codes missed in a row.
    pub fn counters(&self) -> Counters {
        fs::read_to_string(self.folder.join(COUNT))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Notes the codes missed in a row.
    pub fn note(&self, counters: &Counters) -> Result<(), String> {
        let text = serde_json::to_string(counters).map_err(|e| e.to_string())?;
        replace(&self.folder.join(COUNT), text.as_bytes())
    }

    /// The first set-up: the folder is made and closed to the students, then the secret and the
    /// master code are drawn. Refused when the administration is set up already, and when the
    /// folder cannot be closed: nothing is drawn then.
    pub fn create(&self) -> Result<First, String> {
        if self.exists() {
            return Err(tr("The club's administration is already set up.").to_string());
        }
        let sid = own_sid()?;
        fs::create_dir_all(&self.folder).map_err(|e| format!("{}: {e}", self.folder.display()))?;
        if let Err(why) = protect(&self.folder, &sid) {
            let _ = fs::remove_dir(&self.folder);
            return Err(why);
        }
        let (secret, master) = (totp::new_secret(), totp::drawn());
        put(&self.folder.join(CODE), totp::base32(&secret).as_bytes())?;
        put(&self.folder.join(SIGNING), &totp::drawn_bytes::<32>())?;
        put(&self.folder.join(MASTER), master_line(&master).as_bytes())?;
        self.note(&Counters::default())?;
        Ok(First {
            secret: secret.to_vec(),
            master,
        })
    }

    /// Notes that the installer drew the keys: it showed the master code, to nobody at the
    /// keyboard of the door's first opening, which asks for it then (`admin_door`).
    pub fn drawn_at_install(&self) -> Result<(), String> {
        put(&self.folder.join(AT_INSTALL), b"")
    }

    /// Whether the installer drew the keys.
    pub fn drawn_by_installer(&self) -> bool {
        self.folder.join(AT_INSTALL).is_file()
    }

    /// A new secret for the six-digit code, for a new telephone: the old one is good no more.
    pub fn new_secret(&self) -> Result<Vec<u8>, String> {
        let secret = totp::new_secret();
        self.adopt_secret(&secret)?;
        Ok(secret.to_vec())
    }

    /// Writes `secret` as the secret of the six-digit code: one drawn by the door
    /// (`admin_door`), kept until the new telephone showed it.
    pub fn adopt_secret(&self, secret: &[u8]) -> Result<(), String> {
        replace(&self.folder.join(CODE), totp::base32(secret).as_bytes())
    }

    /// A new master code, shown once: the old one is good no more.
    pub fn new_master(&self) -> Result<String, String> {
        let master = totp::drawn();
        replace(&self.folder.join(MASTER), master_line(&master).as_bytes())?;
        Ok(master)
    }

    fn unreadable(&self, file: &str, error: std::io::Error) -> String {
        trf(
            "The administration's file {file} cannot be read ({error}). Open this window from \
             the supervisor's session.",
            &[
                ("file", &format!("admin\\{FOLDER}\\{file}")),
                ("error", &error.to_string()),
            ],
        )
    }

    fn miswritten(&self, file: &str) -> String {
        trf(
            "The administration's file {file} says nothing that can be read.",
            &[("file", &format!("admin\\{FOLDER}\\{file}"))],
        )
    }
}

/// The master code's line: a salt drawn for it, then the hash of the code under that salt.
fn master_line(master: &str) -> String {
    let salt = totp::drawn_bytes::<20>();
    format!(
        "{}:{}",
        totp::hex(&salt),
        totp::hex(&master_hash(&salt, master))
    )
}

/// SHA-256 of the salt, then of the code.
fn master_hash(salt: &[u8], master: &str) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(salt);
    hash.update(master.trim().as_bytes());
    hash.finalize().into()
}

/// Whether two digests are the same, in the same time whether they are or not.
fn same(one: &[u8], other: &[u8]) -> bool {
    one.len() == other.len() && one.iter().zip(other).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// A file written whole: beside itself, then renamed over itself.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = path.with_extension("part");
    fs::write(&part, bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    fs::rename(&part, path).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("{}: {e}", path.display())
    })
}

/// A file made, and only when none is there.
fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(bytes)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether a folder lets nobody in but the system, the administrators and `owner`.
#[derive(Debug, PartialEq, Eq)]
pub enum Closed {
    Yes,
    /// Why not, with the accounts let in.
    No(String),
}

/// Closes `folder` to every account but the system's, the administrators' and `owner`'s: what it
/// held from its parent is taken away. Said when that could not be done or checked, with what to
/// run by hand.
pub fn protect(folder: &Path, owner: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let said = |error: String| {
            trf(
                "The folder {folder} could not be closed to the students ({error}). On the file \
                 server, as an administrator, in the club's folder: icacls \"admin\\keys\" \
                 /inheritance:r /grant:r *S-1-5-18:(OI)(CI)(F) *S-1-5-32-544:(OI)(CI)(F) \
                 *{owner}:(OI)(CI)(F). Then open this window again.",
                &[
                    ("folder", &folder.display().to_string()),
                    ("error", &error),
                    ("owner", owner),
                ],
            )
        };
        icacls(&[
            folder.as_os_str(),
            "/inheritance:r".as_ref(),
            "/grant:r".as_ref(),
            "*S-1-5-18:(OI)(CI)(F)".as_ref(),
            "*S-1-5-32-544:(OI)(CI)(F)".as_ref(),
            OsStr::new(&format!("*{owner}:(OI)(CI)(F)")),
        ])
        .map_err(said)?;
        put(&folder.join(OWNER), owner.as_bytes()).map_err(said)?;
        match closed(folder, owner) {
            Closed::Yes => Ok(()),
            Closed::No(why) => Err(said(why)),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, owner);
        Err(tr("The folder of the keys is closed to the students on Windows only.").to_string())
    }
}

/// Whether `folder` lets nobody in but the system's, the administrators' and `owner`'s accounts,
/// as Windows keeps its rights ([`strangers`]).
pub fn closed(folder: &Path, owner: &str) -> Closed {
    #[cfg(windows)]
    {
        // Its own file each time: two looks at once (the tests) read each other's otherwise.
        static LOOKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let saved = std::env::temp_dir().join(format!(
            "horizon-club-keys-{}-{}.acl",
            std::process::id(),
            LOOKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let looked =
            icacls(&[folder.as_os_str(), "/save".as_ref(), saved.as_os_str()]).and_then(|_| {
                let bytes = fs::read(&saved).map_err(|e| e.to_string());
                let _ = fs::remove_file(&saved);
                bytes
            });
        let bytes = match looked {
            Ok(bytes) => bytes,
            Err(error) => return Closed::No(error),
        };
        let text = if bytes.starts_with(&[0xff, 0xfe]) {
            let units: Vec<u16> = bytes[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        };
        let strangers = strangers(&text, owner).unwrap_or_default();
        if strangers.is_empty() {
            Closed::Yes
        } else {
            Closed::No(trf(
                "these accounts may read it: {accounts}",
                &[("accounts", &strangers.join(", "))],
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, owner);
        Closed::No(String::new())
    }
}

/// This session's account, as Windows names it (a SID).
pub fn own_sid() -> Result<String, String> {
    let said = whoami(&[
        "/user".as_ref(),
        "/fo".as_ref(),
        "csv".as_ref(),
        "/nh".as_ref(),
    ])?;
    let text = String::from_utf8_lossy(&said);
    // `S-1-` then the authority, the sub-authorities, each after a `-`.
    let not_found = || tr("This session's account could not be found.").to_string();
    let Some(at) = text.find("S-1-") else {
        return Err(not_found());
    };
    let digits: String = text[at + "S-1-".len()..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    if digits.is_empty() {
        return Err(not_found());
    }
    Ok(format!("S-1-{digits}"))
}

/// `icacls` run once: what it printed, or its own words when it failed.
fn icacls(args: &[&OsStr]) -> Result<Vec<u8>, String> {
    said(Command::new("icacls").args(args).output(), "icacls")
}

/// `whoami` run once: what it printed, or its own words when it failed.
fn whoami(args: &[&OsStr]) -> Result<Vec<u8>, String> {
    said(Command::new("whoami").args(args).output(), "whoami")
}

fn said(output: std::io::Result<Output>, program: &str) -> Result<Vec<u8>, String> {
    let output = output.map_err(|e| format!("{program}: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "{program}: {}{}",
            String::from_utf8_lossy(&output.stdout).trim(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// The accounts a right is granted to, as `icacls … /save` writes a folder's rights, that are
/// neither the system's, the administrators' nor `owner`'s. `None` when the text is not such a
/// description.
fn strangers(sddl: &str, owner: &str) -> Option<Vec<String>> {
    let text = sddl.trim_start_matches('\u{feff}').trim();
    let line = text.lines().nth(1)?.trim();
    let rest = line.strip_prefix("O:")?;
    let (_owner, rest) = rest.split_once("G:")?;
    let (_group, rest) = rest.split_once("D:")?;
    let owner = spelled(owner);
    let mut rest = &rest[rest.find('(')?..];
    let mut strangers = Vec::new();
    while let Some(ace) = rest.strip_prefix('(') {
        let (inside, after) = ace.split_once(')')?;
        let fields: Vec<&str> = inside.split(';').collect();
        if fields.first() == Some(&"A") {
            if let Some(account) = fields.last() {
                let account = spelled(account);
                if ![SYSTEM, ADMINS, owner].contains(&account) {
                    strangers.push(account.to_owned());
                }
            }
        }
        rest = after;
    }
    Some(strangers)
}

/// An account as a security descriptor spells it: its two-letter names as SIDs.
fn spelled(account: &str) -> &str {
    match account {
        "SY" => SYSTEM,
        "BA" => ADMINS,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn club() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    /// Three codes of the application missed in a row lock the club; a good one starts the
    /// count again; it is the same with the master code, counted apart.
    #[test]
    fn three_codes_missed_in_a_row_are_the_limit() {
        let mut counters = Counters::default();
        assert!(!counters.missed_code());
        assert!(!counters.missed_code());
        assert_eq!(
            counters,
            Counters {
                misses: 2,
                master_misses: 0
            }
        );
        assert!(counters.missed_code());
        assert!(counters.missed_code(), "and it stays at the limit");
        counters.misses = 0;
        assert!(!counters.missed_code());
        let mut counters = Counters::default();
        assert!(!counters.missed_master());
        assert!(!counters.missed_master());
        assert_eq!(counters.misses, 0);
        assert!(counters.missed_master());
        assert_eq!(
            serde_json::from_str::<Counters>("{\"master_misses\": 2}").unwrap(),
            Counters {
                misses: 0,
                master_misses: 2
            }
        );
    }

    /// Who may read a folder as Windows keeps its rights: an account other than the system's,
    /// the administrators' and the owner's is said.
    #[test]
    fn a_stranger_granted_a_right_on_the_folder_is_named() {
        let owner = "S-1-5-21-1-2-3-1001";
        let shut = "admin\\keys\r\nO:S-1-5-21-1-2-3-1001G:S-1-5-21-1-2-3-513D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;S-1-5-21-1-2-3-1001)\r\n";
        assert_eq!(strangers(shut, owner), Some(vec![]));
        assert_eq!(strangers(&format!("\u{feff}{shut}"), owner), Some(vec![]));
        let open = "admin\\keys\r\nO:S-1-5-21-1-2-3-1001G:BAD:AI(A;OICI;FA;;;BA)(A;OICIIO;GR;;;AU)(A;OICI;GR;;;WD)\r\n";
        assert_eq!(
            strangers(open, owner),
            Some(vec!["AU".to_owned(), "WD".to_owned()])
        );
        assert_eq!(strangers("nothing of the kind", owner), None);
    }

    /// For real, on this Windows: the first set-up makes a folder no other account may read,
    /// draws a secret and a master code, keeps the master code as a hash, and refuses a second
    /// set-up. A new telephone gets a new secret; a master code drawn again replaces the old one.
    #[cfg(windows)]
    #[test]
    fn the_first_set_up_closes_the_folder_and_draws_the_codes() {
        let root = club();
        let keys = Keys::at(root.path());
        assert!(!keys.exists());
        let first = keys.create().unwrap();
        assert_eq!(first.secret.len(), totp::SECRET);
        assert_eq!(first.master.len(), 6);
        assert!(keys.exists());
        assert!(keys.readable());
        assert_eq!(closed(&keys.folder, &own_sid().unwrap()), Closed::Yes);
        assert_eq!(keys.secret().unwrap(), first.secret);
        assert_eq!(keys.signing().unwrap().len(), 32);
        assert!(keys.accepts_master(&first.master));
        assert!(!keys.accepts_master("000000") || first.master == "000000");
        // The master code is written nowhere as it is.
        let written = fs::read_to_string(keys.folder.join(MASTER)).unwrap();
        assert!(!written.contains(&first.master), "{written}");
        assert!(keys.create().is_err(), "set up once");
        let new = keys.new_secret().unwrap();
        assert_ne!(new, first.secret);
        assert_eq!(keys.secret().unwrap(), new);
        let again = keys.new_master().unwrap();
        assert!(!keys.accepts_master(&first.master));
        assert!(keys.accepts_master(&again));
        assert_eq!(keys.counters(), Counters::default());
        keys.note(&Counters {
            misses: 2,
            master_misses: 1,
        })
        .unwrap();
        assert_eq!(
            keys.counters(),
            Counters {
                misses: 2,
                master_misses: 1
            }
        );
    }
}
