//! What stands between the club's administration and its window (docs/school-edition/admin.md):
//! the code of six digits at each start, the master code once three were missed, and the first
//! set-up. The window (`HorizonClubLauncher.exe --admin`) asks and this answers; nothing here
//! draws.
//!
//! Three codes missed in a row, the application's or the master's, and the club is locked
//! (`club-admin.json`): nobody plays until the application's code, then the master code, open it
//! again. A master code that opens draws the next one, shown once. The supervisor's own « Tout
//! arrêter » stops the club without locking the door: the application's code opens it again.
use crate::admin_keys::{Counters, Keys, LIMIT};
use crate::club_state::{State, FILE};
use crate::i18n::{tr, trf};
use crate::totp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// What the door asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The administration was never set up: the first set-up draws the keys.
    First,
    /// The keys are there and this session reads them not: the window is the supervisor's.
    Denied(String),
    /// The code the application shows.
    Code,
    /// The club is locked: the application's code, then the master code.
    UnlockCode,
    UnlockMaster,
    /// A new telephone: the master code is asked for, and the new secret is drawn.
    NewPhone,
    /// A secret was drawn: the code the application shows now proves the telephone has it.
    Confirm,
    /// The window is open.
    Open,
}

/// Drawn by the door, to be shown once: the master code to note, the secret to scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub master: Option<String>,
    pub secret: Option<Vec<u8>>,
}

/// The administration's door, for one window.
pub struct Door {
    root: PathBuf,
    keys: Keys,
    ask: Ask,
    drawn: Option<Drawn>,
    signing: Option<[u8; 32]>,
    /// A secret drawn for a new telephone, written once that telephone showed its code.
    pending: Option<Vec<u8>>,
    /// What the door asked for before a new telephone: `back` returns there.
    from: Option<Ask>,
    /// The keys were drawn by the installer, and the door never opened ([`Door::arrive`]): the
    /// master code it showed is asked for once the telephone proved it has the key.
    opening: bool,
}

impl Door {
    pub fn at(root: &Path) -> Door {
        Door {
            root: root.to_path_buf(),
            keys: Keys::at(root),
            ask: Ask::First,
            drawn: None,
            signing: None,
            pending: None,
            from: None,
            opening: false,
        }
    }

    /// The club's folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What the door asks for now.
    pub fn ask(&self) -> &Ask {
        &self.ask
    }

    /// What was drawn and not shown yet.
    pub fn drawn(&self) -> Option<&Drawn> {
        self.drawn.as_ref()
    }

    /// The master code was noted: it is not shown again.
    pub fn noted(&mut self) {
        if let Some(drawn) = &mut self.drawn {
            drawn.master = None;
        }
    }

    /// The key the orders to the launchers are signed with, once the door is open, and until it
    /// is asked for again.
    pub fn signing(&self) -> Option<[u8; 32]> {
        if self.ask == Ask::Open {
            self.signing
        } else {
            None
        }
    }

    /// What the door asks when the window opens.
    pub fn arrive(&mut self) -> Ask {
        self.ask = if self.keys.folder.exists() && !self.keys.readable() {
            Ask::Denied(tr(
                "The keys of the administration are there, and this session does not read them: \
                 open this window from the supervisor's session.",
            )
            .to_string())
        } else if !self.keys.exists() {
            Ask::First
        } else if !self.root.join(FILE).is_file() {
            // The keys are there and the club's file is not: the door never opened. The picture
            // to scan is the key that was drawn, and the master code is asked for after the
            // telephone's own when the installer drew the keys (it showed that code, to nobody
            // at this keyboard). Keys the window drew in an earlier opening, whose master code
            // was on that screen, ask for it no more than then.
            self.opening = self.keys.drawn_by_installer();
            self.drawn = self.keys.secret().ok().map(|secret| Drawn {
                master: None,
                secret: Some(secret),
            });
            Ask::Confirm
        } else if self.club().is_ok_and(|state| state.locked) {
            Ask::UnlockCode
        } else {
            Ask::Code
        };
        self.ask.clone()
    }

    /// The first set-up: the keys are drawn, in a folder closed to the students. The master code
    /// is drawn to be noted once, the secret to be scanned; the application's code confirms it.
    pub fn set_up(&mut self) -> Result<(), String> {
        let first = self.keys.create()?;
        self.opening = false;
        self.pending = Some(first.secret.clone());
        self.drawn = Some(Drawn {
            master: Some(first.master),
            secret: Some(first.secret),
        });
        self.ask = Ask::Confirm;
        Ok(())
    }

    /// A new telephone, for a club that is not locked: the master code is asked for. Asked from
    /// the open window or from the door's asking for the code; [`Door::back`] returns there.
    pub fn new_phone(&mut self) {
        if matches!(self.ask, Ask::Code | Ask::Open) {
            self.from = Some(self.ask.clone());
            self.ask = Ask::NewPhone;
        }
    }

    /// Whether a new telephone was asked for, and the way back is open.
    pub fn can_go_back(&self) -> bool {
        self.from.is_some()
    }

    /// Not now: back to what the door asked for before a new telephone. A first set-up has no
    /// way back: its keys are in place, and its master code was drawn to be noted.
    pub fn back(&mut self) {
        if let Some(from) = self.from.take() {
            self.ask = from;
            self.drawn = None;
            self.pending = None;
        }
    }

    /// For a try of the window nobody sits at (`HORIZON_ADMIN_TRY`), on a club folder made for
    /// it: the keys are drawn and the right codes are said, as the session that reads the keys
    /// could. A session that reads them not gets nothing from it: the secret stays where it is.
    /// `first` stops where the picture to scan is shown; `code` opens the door; `locked` misses
    /// three codes; `master` then says the application's; `unlock` then the master's.
    pub fn tried(&mut self, what: &str) {
        // The secret the telephone was just given, else the one only the supervisor's session reads.
        let right = |this: &mut Self| {
            let secret = this.pending.clone().or_else(|| this.keys.secret().ok());
            if let Some(secret) = secret {
                let _ = this.code(&totp::code(&secret, totp::now()));
            }
        };
        if !self.keys.exists() {
            let _ = self.set_up();
        }
        if what == "first" {
            return;
        }
        right(self);
        if self.ask != Ask::Open {
            return;
        }
        if matches!(what, "locked" | "master" | "unlock") {
            self.arrive();
            let secret = self.keys.secret().unwrap_or_default();
            for _ in 0..LIMIT {
                let _ = self.code(&other_code(&secret));
            }
        }
        if matches!(what, "master" | "unlock") && self.ask == Ask::UnlockCode {
            right(self);
        }
        if what == "unlock" && self.ask == Ask::UnlockMaster {
            if let Some(master) = self.drawn.as_ref().and_then(|drawn| drawn.master.clone()) {
                let _ = self.master(&master);
            }
        }
    }

    fn other(&self) -> String {
        tr("The door asks for something else.").to_string()
    }

    /// The application's code, said at the door.
    pub fn code(&mut self, said: &str) -> Result<(), String> {
        let secret = match &self.pending {
            Some(secret) => secret.clone(),
            None => self.keys.secret()?,
        };
        match &self.ask {
            Ask::Confirm => {
                if !totp::accepts(&secret, said, totp::now()) {
                    return Err(tr(
                        "This is not the code the application shows. Wait for the next one: its \
                         clock may differ from this computer's.",
                    )
                    .to_string());
                }
                self.keys.adopt_secret(&secret)?;
                self.pending = None;
                self.from = None;
                // The telephone has the secret; a master code drawn stays until it is noted.
                if let Some(drawn) = &mut self.drawn {
                    drawn.secret = None;
                }
                if self.opening {
                    // The telephone has the key the installer drew: the master code it showed
                    // says who holds the door.
                    self.ask = Ask::UnlockMaster;
                    return Ok(());
                }
                // The club's file, the first time: an open club, told the key that was just
                // drawn (keys drawn anew replace the ones every launcher was told).
                self.tell(|state| state.key.clear())?;
                self.ask = Ask::Open;
                self.enter()
            }
            Ask::Code | Ask::UnlockCode => {
                if totp::accepts(&secret, said, totp::now()) {
                    self.keys.note(&Counters::default())?;
                    self.ask = if self.ask == Ask::Code {
                        Ask::Open
                    } else {
                        Ask::UnlockMaster
                    };
                    return if self.ask == Ask::Open {
                        self.enter()
                    } else {
                        Ok(())
                    };
                }
                let mut counters = self.keys.counters();
                let limited = counters.missed_code();
                self.keys.note(&counters)?;
                if self.ask == Ask::UnlockCode {
                    // Locked it stays: once three are missed, the count starts again with the
                    // application's code.
                    if limited {
                        self.keys.note(&Counters::default())?;
                    }
                    return Err(if limited {
                        tr(
                            "Three codes missed again: the club stays locked. Start again with \
                             the application's code.",
                        )
                        .to_string()
                    } else {
                        trf(
                            "Wrong code. {left} tries left.",
                            &[("left", &left(counters.misses))],
                        )
                    });
                }
                if limited {
                    self.tell(|state| state.locked = true)?;
                    self.keys.note(&Counters::default())?;
                    self.ask = Ask::UnlockCode;
                    return Err(tr(
                        "Three codes missed: the club is locked. Nobody plays until the \
                         application's code and the master code open it again.",
                    )
                    .to_string());
                }
                Err(trf(
                    "Wrong code. {left} tries left before the club is locked.",
                    &[("left", &left(counters.misses))],
                ))
            }
            _ => Err(self.other()),
        }
    }

    /// The master code, said at the door.
    pub fn master(&mut self, said: &str) -> Result<(), String> {
        if !matches!(self.ask, Ask::UnlockMaster | Ask::NewPhone) {
            return Err(self.other());
        }
        if self.keys.accepts_master(said) {
            self.keys.note(&Counters::default())?;
            if self.ask == Ask::UnlockMaster {
                self.tell(|state| state.locked = false)?;
                // The first opening ends as one does: the master code the installer showed stays.
                if std::mem::take(&mut self.opening) {
                    self.drawn = None;
                    self.ask = Ask::Open;
                    return self.enter();
                }
                let master = self.keys.new_master()?;
                self.drawn = Some(Drawn {
                    master: Some(master),
                    secret: None,
                });
                // The club is open again, and the door asks the application's code again.
                self.ask = Ask::Code;
            } else {
                let secret = totp::new_secret();
                self.pending = Some(secret.to_vec());
                self.drawn = Some(Drawn {
                    master: None,
                    secret: Some(secret.to_vec()),
                });
                self.ask = Ask::Confirm;
            }
            return Ok(());
        }
        let mut counters = self.keys.counters();
        let limited = counters.missed_master();
        let noted = if limited {
            Counters::default()
        } else {
            counters
        };
        self.keys.note(&noted)?;
        if limited {
            self.opening = false;
            self.tell(|state| state.locked = true)?;
            self.ask = Ask::UnlockCode;
            return Err(tr(
                "Three master codes missed: the club is locked. Start again with the \
                 application's code.",
            )
            .to_string());
        }
        Err(trf(
            "Wrong master code. {left} tries left.",
            &[("left", &left(counters.master_misses))],
        ))
    }

    fn enter(&mut self) -> Result<(), String> {
        self.signing = Some(self.keys.signing()?);
        Ok(())
    }

    /// What the club's administration says to every launcher, as the file says it.
    pub fn club(&self) -> Result<State, String> {
        State::read(&self.root)?.ok_or_else(|| {
            trf(
                "The club has no {file} yet: set the administration up first.",
                &[("file", FILE)],
            )
            .to_string()
        })
    }

    /// Changes what the administration says to every launcher, and writes the club's file again.
    /// A file that is not there is written anew, with its salt and the public half of the key
    /// the orders are signed with: the first opening has none to change, and one that was lost on
    /// the way must not keep three codes missed from locking the club. A file that cannot be read
    /// is not taken for a lost one: it is left as it is, and why is said.
    fn tell(&self, change: impl FnOnce(&mut State)) -> Result<(), String> {
        let mut state = State::read(&self.root)?.unwrap_or_default();
        change(&mut state);
        state.version = 1;
        if crate::club_state::decode(&state.salt).is_none_or(|salt| salt.is_empty()) {
            state.salt = totp::hex(&totp::drawn_bytes::<16>());
        }
        if crate::club_state::decode(&state.key).is_none_or(|key| key.is_empty()) {
            state.key = totp::hex(&crate::agent::public(&self.keys.signing()?));
        }
        state.write(&self.root)
    }

    /// « Tout arrêter »: nobody plays, and the hosted servers stop, until the supervisor opens
    /// the club again with the application's code.
    pub fn stop_everything(&self) -> Result<(), String> {
        self.tell(|state| state.stopped = true)
    }

    pub fn open_club(&self) -> Result<(), String> {
        self.tell(|state| {
            state.locked = false;
            state.stopped = false;
        })
    }

    /// Keeps the session of `id` out of the club, on every computer.
    pub fn keep_out(&self, id: &str) -> Result<(), String> {
        self.tell(|state| {
            if !state.excludes(id) {
                state.excluded.push(id.to_owned());
            }
        })
    }

    pub fn take_back(&self, id: &str) -> Result<(), String> {
        self.tell(|state| state.excluded.retain(|kept| kept != id))
    }

    /// The name the session of `id` plays under, whatever its login says.
    pub fn impose(&self, id: &str, name: &str) -> Result<(), String> {
        if !crate::club_state::is_name(name) {
            return Err(trf(
                "{name} is not a name the game takes.",
                &[("name", name)],
            ));
        }
        self.tell(|state| {
            state.names.insert(id.to_owned(), name.to_owned());
        })
    }

    /// The name is the login's again.
    pub fn free(&self, id: &str) -> Result<(), String> {
        self.tell(|state| {
            state.names.remove(id);
        })
    }
}

fn left(misses: u8) -> String {
    (LIMIT - misses).to_string()
}

/// A code the application does not show now: whatever the right one is, this is another.
fn other_code(secret: &[u8]) -> String {
    if secret.is_empty() || totp::code(secret, totp::now()) == "000000" {
        "111111".to_owned()
    } else {
        "000000".to_owned()
    }
}

/// Someone who came to the club, as the administration's window remembers them: a session's
/// identifier is nothing to read, so the window keeps what it saw next to it
/// (`admin\keys\people.json`, closed to the students).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// The player name they had when they were last first seen.
    pub name: String,
    /// The computer they were seen at.
    pub computer: String,
    /// When they were seen with the launcher open: seconds since the epoch.
    pub seen: u64,
}

const PEOPLE: &str = "people.json";
/// How many the window remembers: the longest unseen are left out.
const KNOWN_MOST: usize = 2000;

/// Who came to the club, by identifier.
pub fn known(root: &Path) -> BTreeMap<String, Known> {
    fs::read_to_string(Keys::at(root).folder.join(PEOPLE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Remembers who was seen: each identifier with what was seen of them, the first time, and when
/// the name they play under changes. Written where only the supervisor reads; said when that
/// cannot be.
pub fn remember(
    root: &Path,
    seen: impl IntoIterator<Item = (String, Known)>,
) -> Result<(), String> {
    let mut people = known(root);
    let mut changed = false;
    for (id, known) in seen {
        if people
            .get(&id)
            .is_some_and(|before| before.name == known.name)
        {
            continue;
        }
        people.insert(id, known);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    let mut order: Vec<(String, Known)> = people.into_iter().collect();
    order.sort_by_key(|(_, known)| std::cmp::Reverse(known.seen));
    order.truncate(KNOWN_MOST);
    let kept: BTreeMap<String, Known> = order.into_iter().collect();
    let path = Keys::at(root).folder.join(PEOPLE);
    fs::write(
        &path,
        serde_json::to_string(&kept)
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )
    .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn club() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    /// What the door says, in the language the tests run in.
    fn said(text: &str) -> String {
        crate::i18n::tr_in(crate::i18n::current(), text).to_string()
    }

    /// A code of another secret: wrong, unless the drawn one happens to be the same.
    fn wrong_code() -> String {
        totp::code(b"another secret of 20", totp::now())
    }

    fn good_code(secret: &[u8]) -> String {
        totp::code(secret, totp::now())
    }

    /// The first set-up draws a master code and a secret; the application's code opens. Three
    /// codes missed lock the club; the application's code then the master code open it again,
    /// and draw the next master code. Three of either missed while locked keep it so.
    #[cfg(windows)]
    #[test]
    fn three_codes_missed_lock_the_club_and_the_master_code_opens_it() {
        let root = club();
        let mut door = Door::at(root.path());
        assert_eq!(door.arrive(), Ask::First);
        door.set_up().unwrap();
        assert_eq!(door.ask(), &Ask::Confirm);
        let drawn = door.drawn().unwrap().clone();
        let (secret, master) = (drawn.secret.unwrap(), drawn.master.unwrap());
        assert_eq!(master.len(), 6);
        assert_eq!(door.signing(), None, "nothing is signed before the code");
        assert!(door
            .code(&wrong_code())
            .unwrap_err()
            .contains("not the code"));
        door.code(&good_code(&secret)).unwrap();
        assert_eq!(door.ask(), &Ask::Open);
        assert!(door.signing().is_some_and(|key| key != [0; 32]));
        let state = door.club().unwrap();
        assert_eq!(
            (state.version, state.locked, state.stopped),
            (1, false, false)
        );
        assert_eq!(
            state.key,
            totp::hex(&crate::agent::public(&door.signing().unwrap()))
        );
        assert_eq!(crate::club_state::decode(&state.salt).unwrap().len(), 16);
        door.noted();
        assert_eq!(door.drawn().unwrap().master, None, "shown once");

        // The window opens again: the code is asked for.
        assert_eq!(door.arrive(), Ask::Code);
        assert_eq!(
            door.code(&wrong_code()).unwrap_err(),
            said("Wrong code. 2 tries left before the club is locked.")
        );
        assert!(!door.club().unwrap().locked);
        door.code(&wrong_code()).unwrap_err();
        assert!(door
            .code(&wrong_code())
            .unwrap_err()
            .contains("the club is locked"));
        assert!(door.club().unwrap().locked);
        assert_eq!(door.ask(), &Ask::UnlockCode);
        assert_eq!(door.keys.counters(), Counters::default());
        assert_eq!(
            door.arrive(),
            Ask::UnlockCode,
            "a window opened then finds the club locked"
        );

        // While locked, three more change nothing: the club stays locked and the count starts again.
        door.code(&wrong_code()).unwrap_err();
        assert_eq!(
            door.code(&wrong_code()).unwrap_err(),
            said("Wrong code. 1 tries left.")
        );
        assert!(door
            .code(&wrong_code())
            .unwrap_err()
            .contains("stays locked"));
        assert_eq!(door.ask(), &Ask::UnlockCode);
        assert_eq!(door.keys.counters(), Counters::default());
        door.code(&good_code(&secret)).unwrap();
        assert_eq!(door.ask(), &Ask::UnlockMaster);

        let wrong = if master == "000000" {
            "111111"
        } else {
            "000000"
        };
        assert_eq!(
            door.master(wrong).unwrap_err(),
            said("Wrong master code. 2 tries left.")
        );
        assert_eq!(
            door.master(wrong).unwrap_err(),
            said("Wrong master code. 1 tries left.")
        );
        assert!(door
            .master(wrong)
            .unwrap_err()
            .contains("Three master codes missed"));
        assert!(door.club().unwrap().locked);
        assert_eq!(door.ask(), &Ask::UnlockCode);
        assert_eq!(door.keys.counters(), Counters::default());

        // The application's code, then the master code: the club is open, the next master code
        // is drawn, and the door asks the application's code again.
        door.code(&good_code(&secret)).unwrap();
        door.master(&master).unwrap();
        assert!(!door.club().unwrap().locked);
        assert_eq!(door.ask(), &Ask::Code);
        let next = door.drawn().unwrap().master.clone().unwrap();
        assert_ne!(next, master);
        assert!(!door.keys.accepts_master(&master));
        assert!(door.keys.accepts_master(&next));
        door.code(&good_code(&secret)).unwrap();
        assert_eq!(door.ask(), &Ask::Open);
        assert_eq!(Door::at(root.path()).arrive(), Ask::Code);
    }

    /// A new telephone asks for the master code; the new secret is written only once the new
    /// telephone showed its code, so a set-up left before then loses nothing. Three master codes
    /// missed lock the club.
    #[cfg(windows)]
    #[test]
    fn a_new_telephone_needs_the_master_code_then_its_own() {
        let root = club();
        let mut door = Door::at(root.path());
        door.arrive();
        door.set_up().unwrap();
        let drawn = door.drawn().unwrap().clone();
        let (secret, master) = (drawn.secret.unwrap(), drawn.master.unwrap());
        door.code(&good_code(&secret)).unwrap();
        assert_eq!(door.ask(), &Ask::Open);
        door.new_phone();
        assert_eq!(door.ask(), &Ask::NewPhone);
        door.back();
        assert_eq!(door.ask(), &Ask::Open, "back to the open window");
        // From the door's asking for the code as well.
        assert_eq!(door.arrive(), Ask::Code);
        door.new_phone();
        assert_eq!(door.ask(), &Ask::NewPhone);
        door.back();
        assert_eq!(door.ask(), &Ask::Code);
        door.new_phone();
        let wrong = if master == "000000" {
            "111111"
        } else {
            "000000"
        };
        assert_eq!(
            door.master(wrong).unwrap_err(),
            said("Wrong master code. 2 tries left.")
        );
        door.master(wrong).unwrap_err();
        assert!(door.master(wrong).unwrap_err().contains("club is locked"));
        assert!(door.club().unwrap().locked);
        assert_eq!(door.ask(), &Ask::UnlockCode);
        door.code(&good_code(&secret)).unwrap();
        door.master(&master).unwrap();
        let next = door.drawn().unwrap().master.clone().unwrap();
        door.code(&good_code(&secret)).unwrap();
        assert_eq!(door.ask(), &Ask::Open);

        door.new_phone();
        door.master(&next).unwrap();
        assert_eq!(door.ask(), &Ask::Confirm);
        let new = door.drawn().unwrap().secret.clone().unwrap();
        assert_ne!(new, secret);
        assert_eq!(
            door.keys.secret().unwrap(),
            secret,
            "the old one is good until the new one is proved"
        );
        assert!(door.code(&good_code(&secret)).is_err());
        door.code(&good_code(&new)).unwrap();
        assert_eq!(door.keys.secret().unwrap(), new);
        assert_eq!(door.ask(), &Ask::Open);
        assert_eq!(Door::at(root.path()).arrive(), Ask::Code);
    }

    /// A session that reads no key is told whose the window is.
    #[cfg(windows)]
    #[test]
    fn a_session_that_reads_no_key_is_told_so() {
        let root = club();
        Door::at(root.path()).set_up().unwrap();
        // The folder is there, and this session reads it not: as a student's would.
        let keys = Keys::at(root.path());
        let _ = std::fs::remove_file(keys.folder.join("code"));
        assert!(matches!(Door::at(root.path()).arrive(), Ask::Denied(_)));
    }

    /// The installer draws the keys and shows the master code. The first opening scans the key
    /// that was drawn, proves the telephone has it, then the master code: whoever opens the
    /// window first without it holds nothing. That master code stays, and the door is never
    /// asked for it again. Three missed lock the club like anywhere.
    #[cfg(windows)]
    #[test]
    fn the_keys_the_installer_drew_open_with_its_master_code_once() {
        let root = club();
        let keys = Keys::at(root.path());
        let drawn = keys.create().unwrap();
        keys.drawn_at_install().unwrap();
        let mut door = Door::at(root.path());
        assert_eq!(door.arrive(), Ask::Confirm);
        assert_eq!(
            door.drawn().unwrap().secret.as_deref(),
            Some(drawn.secret.as_slice())
        );
        assert_eq!(
            door.drawn().unwrap().master,
            None,
            "the installer showed it"
        );
        door.code(&good_code(&drawn.secret)).unwrap();
        assert_eq!(door.ask(), &Ask::UnlockMaster);
        assert_eq!(door.signing(), None, "the door is not open yet");
        assert!(!root.path().join(FILE).exists());
        let wrong = if drawn.master == "000000" {
            "111111"
        } else {
            "000000"
        };
        assert_eq!(
            door.master(wrong).unwrap_err(),
            said("Wrong master code. 2 tries left.")
        );
        door.master(&drawn.master).unwrap();
        assert_eq!(door.ask(), &Ask::Open);
        assert!(door.signing().is_some());
        assert_eq!(
            door.drawn(),
            None,
            "no other master code is drawn at the first opening"
        );
        let state = door.club().unwrap();
        assert_eq!((state.version, state.locked), (1, false));
        assert_eq!(
            state.key,
            totp::hex(&crate::agent::public(&door.signing().unwrap()))
        );
        // The next opening asks for the application's code, as always.
        let mut door = Door::at(root.path());
        assert_eq!(door.arrive(), Ask::Code);
        door.code(&good_code(&drawn.secret)).unwrap();
        assert_eq!(door.ask(), &Ask::Open);
        assert!(keys.accepts_master(&drawn.master), "the master code stays");

        // Keys drawn by the installer and never opened: three master codes missed lock the club.
        let root = club();
        let keys = Keys::at(root.path());
        let drawn = keys.create().unwrap();
        keys.drawn_at_install().unwrap();
        let mut door = Door::at(root.path());
        door.arrive();
        door.code(&good_code(&drawn.secret)).unwrap();
        for _ in 0..LIMIT {
            let _ = door.master(wrong);
        }
        assert!(door.club().unwrap().locked);
        assert_eq!(door.ask(), &Ask::UnlockCode);
    }

    /// Keys the window drew, in an opening that ended before the telephone showed its code: the
    /// next opening scans the same key and opens, without the master code that was on the earlier
    /// screen, which nobody may have noted.
    #[cfg(windows)]
    #[test]
    fn keys_the_window_drew_are_confirmed_without_the_master_code() {
        let root = club();
        let mut door = Door::at(root.path());
        door.set_up().unwrap();
        let secret = door.drawn().unwrap().secret.clone().unwrap();
        assert!(!root.path().join(FILE).exists());
        let mut again = Door::at(root.path());
        assert_eq!(again.arrive(), Ask::Confirm);
        assert_eq!(
            again.drawn().unwrap().secret.as_deref(),
            Some(secret.as_slice()),
            "the key that was drawn is the one to scan"
        );
        assert_eq!(again.drawn().unwrap().master, None);
        again.code(&good_code(&secret)).unwrap();
        assert_eq!(again.ask(), &Ask::Open);
        assert!(again.signing().is_some());
        assert!(
            root.path().join(FILE).is_file(),
            "the club's file, written once"
        );
        assert_eq!(Door::at(root.path()).arrive(), Ask::Code);
    }

    /// Keys drawn again (an administrator of the file server took the lost ones away): the
    /// launchers are told the new key, and the sessions keep their identifiers, so those kept out
    /// stay out.
    #[cfg(windows)]
    #[test]
    fn keys_drawn_again_are_told_to_every_launcher() {
        let root = club();
        let mut door = Door::at(root.path());
        door.set_up().unwrap();
        let secret = door.drawn().unwrap().secret.clone().unwrap();
        door.code(&good_code(&secret)).unwrap();
        let before = door.club().unwrap();
        door.keep_out("one").unwrap();
        drop(door);
        std::fs::remove_dir_all(Keys::at(root.path()).folder).unwrap();
        let mut again = Door::at(root.path());
        assert_eq!(again.arrive(), Ask::First);
        again.set_up().unwrap();
        let secret = again.drawn().unwrap().secret.clone().unwrap();
        assert_eq!(again.signing(), None);
        again.code(&good_code(&secret)).unwrap();
        assert_eq!(again.ask(), &Ask::Open);
        let after = again.club().unwrap();
        assert_eq!(after.salt, before.salt, "sessions keep their identifiers");
        assert_eq!(after.excluded, ["one"]);
        assert_ne!(after.key, before.key);
        assert_eq!(
            after.key,
            totp::hex(&crate::agent::public(&again.signing().unwrap()))
        );
    }

    /// For a try of the window: each scenario starts from a club folder made for it and ends
    /// where its page is to be seen.
    #[cfg(windows)]
    #[test]
    fn a_try_of_the_window_ends_where_its_page_is() {
        for (what, ask, locked) in [
            ("first", Ask::Confirm, None),
            ("code", Ask::Open, Some(false)),
            ("locked", Ask::UnlockCode, Some(true)),
            ("master", Ask::UnlockMaster, Some(true)),
            ("unlock", Ask::Code, Some(false)),
        ] {
            let root = club();
            let mut door = Door::at(root.path());
            assert_eq!(door.arrive(), Ask::First);
            door.tried(what);
            assert_eq!(door.ask(), &ask, "{what}");
            if let Some(locked) = locked {
                assert_eq!(door.club().unwrap().locked, locked, "{what}");
            } else {
                assert!(!root.path().join(FILE).exists(), "{what}");
            }
            match what {
                "first" => {
                    let drawn = door.drawn().unwrap();
                    assert_eq!(drawn.master.as_deref().map(str::len), Some(6));
                    assert!(drawn.secret.is_some());
                    assert_eq!(door.signing(), None);
                }
                "code" => {
                    let master = door.drawn().unwrap().master.clone().unwrap();
                    assert_eq!(master.len(), 6, "shown over the open window until noted");
                    assert!(door.signing().is_some());
                }
                "unlock" => {
                    let master = door.drawn().unwrap().master.clone().unwrap();
                    assert!(door.keys.accepts_master(&master), "the next master code");
                    assert!(door.signing().is_none(), "the code is asked for again");
                }
                _ => (),
            }
        }
    }

    /// « Tout arrêter » stops the club without locking the door: every launcher refuses to play
    /// until the supervisor opens it again with the application's code. A session is kept out
    /// of the club, taken back, and made to play under a name.
    #[test]
    fn the_supervisor_stops_the_club_and_keeps_sessions_out() {
        let root = club();
        let door = Door::at(root.path());
        // Never set up: there is no key to sign with.
        assert!(door.keep_out("one").unwrap_err().contains("signing"));
        let file = State {
            version: 1,
            salt: "ab".into(),
            key: "cd".into(),
            ..State::default()
        };
        file.write(root.path()).unwrap();
        door.stop_everything().unwrap();
        assert!(door.club().unwrap().stopped);
        assert_eq!(
            crate::club_state::refusal_in(&door.club().unwrap(), "dupont.marie"),
            Some(crate::club_state::Refusal::Locked)
        );
        door.open_club().unwrap();
        assert_eq!(door.club().unwrap(), file);
        door.keep_out("one").unwrap();
        door.keep_out("one").unwrap();
        assert_eq!(door.club().unwrap().excluded, ["one"]);
        door.take_back("one").unwrap();
        assert!(door.club().unwrap().excluded.is_empty());
        assert!(door.impose("two", "Marie; del").is_err());
        door.impose("two", "Marie_D").unwrap();
        assert_eq!(door.club().unwrap().imposes("two"), Some("Marie_D"));
        door.free("two").unwrap();
        assert!(door.club().unwrap().names.is_empty());
    }

    /// The window remembers who came by identifier, the first time, and forgets the longest
    /// unseen.
    #[test]
    fn who_came_is_remembered_by_identifier() {
        let root = club();
        // Where the supervisor's secrets are: a club whose administration is set up.
        std::fs::create_dir_all(Keys::at(root.path()).folder).unwrap();
        assert!(known(root.path()).is_empty());
        let seen = |name: &str, computer: &str, at: u64| Known {
            name: name.into(),
            computer: computer.into(),
            seen: at,
        };
        // Seen later than everyone the crowd below is dated.
        let late = (KNOWN_MOST + 100) as u64;
        remember(
            root.path(),
            [("one".to_owned(), seen("Marie", "PC-1", late))],
        )
        .unwrap();
        remember(root.path(), [("one".to_owned(), seen("Marie", "PC-9", 20))]).unwrap();
        assert_eq!(
            known(root.path())["one"],
            seen("Marie", "PC-1", late),
            "the first time"
        );
        let many = (0..KNOWN_MOST + 10).map(|at| (format!("id{at}"), seen("Li", "PC", at as u64)));
        remember(root.path(), many).unwrap();
        let people = known(root.path());
        assert_eq!(people.len(), KNOWN_MOST);
        assert!(people.contains_key("one"), "seen later than the crowd");
        assert!(
            !people.contains_key("id3"),
            "the longest unseen are left out"
        );
        // Where only the supervisor writes: a club without the folder says why.
        let nowhere = root.path().join("nowhere");
        assert!(remember(
            &nowhere,
            [("one".to_owned(), seen("Marie", "PC-1", 10))].into_iter()
        )
        .unwrap_err()
        .contains("people.json"));
        assert!(!nowhere.exists());
    }
}
