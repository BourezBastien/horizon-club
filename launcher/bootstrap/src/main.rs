//! Horizon Club's stable entry point. The shortcut on every desktop points here, and it starts
//! the launcher's current version from `app\<version>` beside it. The supervisor publishes a new
//! launcher by adding its folder and changing one line in `app\current.txt`; this executable
//! never changes.
//!
//! It lives at the share's root, and a copy of it is what each PC of the room gets: the
//! installer writes the club folder's address into that copy ([`ADDRESS`]), so, taken onto a
//! desktop, it still starts the launcher from the share. The program at the root needs no
//! address: the folder is its own.
//!
//! It takes no arguments and gives the launcher none: it only goes to the launcher's folder and
//! starts the launcher by its name. The launcher finds the club's folder from its own place.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The launcher's executable inside `app\<version>`.
const LAUNCHER: &str = "HorizonClubLauncher.exe";
/// The file that says a folder is the club's: its configuration.
const CLUB_FILE: &str = "club.toml";
/// The product's folder in the user's local data: the logs.
const DATA: &str = "HorizonClub";

/// The start of [`ADDRESS`] in this program's file, by which the installer finds it.
const MARK: [u8; 16] = *b"HorizonClub:root";
/// The most an address takes: UTF-16 units, two bytes each.
const ADDRESS_UNITS: usize = 1024;

/// The club folder's address, as the installer writes it into this program's own file: the
/// [`MARK`], then the address's length in UTF-16 units, then the address. A file nobody wrote
/// in holds no address (its length reads as 0xFFFF).
static ADDRESS: [u8; MARK.len() + 2 + 2 * ADDRESS_UNITS] = with_mark();

/// [`ADDRESS`] as it is built: the mark, then nothing but 0xFF.
const fn with_mark() -> [u8; MARK.len() + 2 + 2 * ADDRESS_UNITS] {
    let mut slot = [0xFF; MARK.len() + 2 + 2 * ADDRESS_UNITS];
    let mut at = 0;
    while at < MARK.len() {
        slot[at] = MARK[at];
        at += 1;
    }
    slot
}

fn main() {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => fail(&data_dir(), &say(Message::Exe, &[&e.to_string()])),
    };
    let (root, elsewhere) = root_of(&exe);
    // `HORIZON_BOOTSTRAP_WHERE`: says which folder it would start the launcher from (the address
    // its file carries, when it carries one), and starts nothing. For a check of a copy of this
    // program.
    if std::env::var_os("HORIZON_BOOTSTRAP_WHERE").is_some_and(|set| !set.is_empty()) {
        println!("{}", elsewhere.as_deref().unwrap_or(&root).display());
        return;
    }
    let data = data_dir();
    if let Some(address) = elsewhere {
        fail(&data, &say(Message::Unreachable, &[&address.display()]));
    }
    let _ = std::fs::create_dir_all(&data);
    let code = match run(&root, &data) {
        Ok(code) => code,
        Err(message) => fail(&data, &message),
    };
    std::process::exit(code);
}

/// The club's folder for the program at `exe`, and, when its file carries an address that names
/// no folder it can reach, that address: its own folder, when that holds `app\current.txt` (the
/// program at the share's root); else the address its file carries, when that folder is a club's.
fn root_of(exe: &Path) -> (PathBuf, Option<PathBuf>) {
    let beside = exe.parent().map(PathBuf::from).unwrap_or_default();
    if beside.join("app").join("current.txt").is_file() {
        return (beside, None);
    }
    match address() {
        Some(root) if root.join(CLUB_FILE).is_file() => (root, None),
        elsewhere => (beside, elsewhere),
    }
}

/// The address this program's file carries, if the installer wrote one. Read in spite of the
/// optimiser: the file is changed after it is built.
fn address() -> Option<PathBuf> {
    address_in(std::hint::black_box(&ADDRESS))
}

/// [`address`] where it lies in a program's bytes: [`MARK`], the length, the UTF-16 address.
fn address_in(slot: &[u8]) -> Option<PathBuf> {
    let (mark, rest) = slot.split_at_checked(MARK.len())?;
    if mark != MARK {
        return None;
    }
    let (length, units) = rest.split_at_checked(2)?;
    let length = u16::from_le_bytes([length[0], length[1]]) as usize;
    if length == 0 || length > ADDRESS_UNITS {
        return None;
    }
    let units: Vec<u16> = units[..2 * length]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_wide(&units)))
    }
    #[cfg(not(windows))]
    {
        Some(PathBuf::from(String::from_utf16_lossy(&units)))
    }
}

fn run(root: &Path, data: &Path) -> Result<i32, String> {
    let version = read_version(&current_file(root))?;
    let folder = root.join("app").join(version.get());
    if !folder.join(LAUNCHER).is_file() {
        return Err(say(
            Message::NoLauncher,
            &[&version.get(), &folder.display()],
        ));
    }
    // The launcher is found by its name: its folder comes first in the search path the launcher
    // starts with (Rust looks there before the system folders, never in the current folder).
    std::env::set_current_dir(&folder).map_err(|_| say(Message::Go, &[&folder.display()]))?;
    let status = start(&folder).map_err(|e| say(Message::Start, &[&e.to_string()]))?;
    let code = status.code().unwrap_or(1);
    if code != 0 {
        log_line(data, &say(Message::Exited, &[&code.to_string()]));
    }
    Ok(code)
}

/// Where a program started by this one is looked for: the launcher's folder, then this one's
/// own search path, so the launcher finds the tools it starts as this one does.
fn search_path(folder: &Path) -> std::ffi::OsString {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(
        std::iter::once(folder.to_path_buf()).chain(std::env::split_paths(&inherited)),
    )
    .unwrap_or(inherited)
}

/// The launcher's version, one line, in `app\current.txt` beside the versioned folders.
fn current_file(root: &Path) -> PathBuf {
    root.join("app").join("current.txt")
}

/// A launcher version as `app\current.txt` names it: a folder name and nothing else, so it
/// cannot leave `app\`.
struct Version(String);

impl Version {
    fn get(&self) -> &str {
        &self.0
    }
}

fn read_version(path: &Path) -> Result<Version, String> {
    let text =
        std::fs::read_to_string(path).map_err(|_| say(Message::NoCurrent, &[&path.display()]))?;
    let name = text.trim();
    let plain = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if plain && name != "." && name != ".." {
        Ok(Version(name.to_owned()))
    } else {
        Err(say(Message::BadCurrent, &[&path.display()]))
    }
}

/// Start the launcher, the one program of the folder it is looked for in (`LAUNCHER`): a fixed
/// name, no argument, no shell, nothing to read.
fn start(folder: &Path) -> std::io::Result<std::process::ExitStatus> {
    let mut command = Command::new("HorizonClubLauncher.exe");
    command
        .env("PATH", search_path(folder))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.spawn()?.wait()
}

fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(DATA)
}

/// End with the message: in the log, and where the player sees it.
fn fail(data: &Path, message: &str) -> ! {
    log_line(data, message);
    alert(message);
    std::process::exit(1)
}

fn log_line(data: &Path, message: &str) {
    use std::io::Write;
    let path = data.join("bootstrap.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{message}");
    }
}

/// What this executable can say: French, else English.
#[derive(Clone, Copy)]
enum Message {
    Exe,
    NoCurrent,
    BadCurrent,
    NoLauncher,
    Go,
    Start,
    Exited,
    Unreachable,
}

impl Message {
    fn text(self) -> (&'static str, &'static str) {
        use Message::*;
        match self {
            Exe => (
                "Horizon Club : impossible de trouver cet exécutable ({0}).",
                "Horizon Club: cannot find this executable ({0}).",
            ),
            // What a supervisor who opened this program before installing needs to read: the
            // installer makes the folder; a student shows the line to the supervisor.
            NoCurrent => (
                "Horizon Club n'est pas installé dans ce dossier ({0} est introuvable). Le responsable du club doit ouvrir HorizonClubSetup.exe une seule fois, dans le dossier du club.",
                "Horizon Club is not installed in this folder ({0} was not found). The club's supervisor has to open HorizonClubSetup.exe once, in the club's folder.",
            ),
            BadCurrent => (
                "Horizon Club : {0} ne donne pas une version valide. Préviens le responsable du club.",
                "Horizon Club: {0} does not name a valid version. Tell the club's supervisor.",
            ),
            NoLauncher => (
                "Horizon Club : le launcher de la version {0} est introuvable ({1}). Préviens le responsable du club.",
                "Horizon Club: the launcher of version {0} was not found ({1}). Tell the club's supervisor.",
            ),
            Go => (
                "Horizon Club : le dossier {0} est inaccessible. Préviens le responsable du club.",
                "Horizon Club: the folder {0} cannot be reached. Tell the club's supervisor.",
            ),
            Start => (
                "Horizon Club : le launcher n'a pas pu démarrer ({0}).",
                "Horizon Club: the launcher could not start ({0}).",
            ),
            Exited => (
                "Le launcher s'est arrêté avec le code {0}.",
                "The launcher exited with code {0}.",
            ),
            // A copy of the program taken onto a PC, on a network where the share is not to be
            // reached (the college's is closed, the PC is elsewhere).
            Unreachable => (
                "Horizon Club ne trouve pas le dossier du club ({0}). Cet ordinateur est-il sur le réseau du collège ?",
                "Horizon Club cannot find the club's folder ({0}). Is this computer on the college's network?",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The place the installer finds in a program's file, and writes after.
    fn place() -> Vec<u8> {
        ADDRESS.to_vec()
    }

    /// What the installer writes: the address's length in UTF-16 units, then the address.
    fn written(address: &str) -> Vec<u8> {
        let units: Vec<u16> = address.encode_utf16().collect();
        let mut slot = place();
        slot[MARK.len()..MARK.len() + 2].copy_from_slice(&(units.len() as u16).to_le_bytes());
        for (at, unit) in units.iter().enumerate() {
            slot[MARK.len() + 2 + 2 * at..MARK.len() + 4 + 2 * at]
                .copy_from_slice(&unit.to_le_bytes());
        }
        slot
    }

    /// A program the installer wrote an address into leads to that folder, whatever its own
    /// place; one nobody wrote in carries none.
    #[test]
    fn a_program_carries_the_club_folder_s_address_when_the_installer_wrote_it() {
        for address in [
            r"\\serveur\Horizon",
            r"\\file-server.college.edu\clubs\minecraft\Horizon",
            r"C:\Users\Bastien\Documents\Projects\horizon\dist\HorizonClub",
            "D://un dossier/avec des accents/éè",
        ] {
            assert_eq!(
                address_in(&written(address)),
                Some(PathBuf::from(address)),
                "{address}"
            );
        }
        assert_eq!(address_in(&place()), None, "a file nobody wrote in");
        let mut other = place();
        other[0] ^= 0xFF;
        assert_eq!(address_in(&other), None, "another mark");
        let mut long = place();
        long[MARK.len()..MARK.len() + 2]
            .copy_from_slice(&((ADDRESS_UNITS + 1) as u16).to_le_bytes());
        assert_eq!(address_in(&long), None);
    }

    /// The mark is in the place, once, where the installer looks for it.
    #[test]
    fn the_mark_opens_the_place() {
        assert_eq!(&place()[..MARK.len()], &MARK);
        assert!(place()[MARK.len()..].iter().all(|byte| *byte == 0xFF));
    }
}

fn say(message: Message, args: &[&dyn std::fmt::Display]) -> String {
    let (french, english) = message.text();
    let mut text = if french_ui() { french } else { english }.to_owned();
    for (n, arg) in args.iter().enumerate() {
        text = text.replace(&format!("{{{n}}}"), &arg.to_string());
    }
    text
}

#[cfg(windows)]
mod platform {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            window: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }

    /// The player's Windows is in French (its primary language code is 0x0c).
    pub fn french_ui() -> bool {
        // SAFETY: `GetUserDefaultUILanguage` takes nothing and reads the user's profile.
        unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x0c }
    }

    /// A message box with an error icon. A release build has no console: this is its only output.
    pub fn alert(text: &str) {
        if cfg!(debug_assertions) {
            eprintln!("{text}");
            return;
        }
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (text, caption) = (wide(text), wide("Horizon Club"));
        const MB_ICONERROR: u32 = 0x10;
        // SAFETY: both strings end with a null character, and the window may be none.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                MB_ICONERROR,
            );
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn french_ui() -> bool {
        std::env::var("LANG").is_ok_and(|l| l.starts_with("fr"))
    }

    pub fn alert(text: &str) {
        eprintln!("Horizon Club: {text}");
    }
}

use platform::{alert, french_ui};
