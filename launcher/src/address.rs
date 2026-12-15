//! The club folder's address written into the root program's file (`HorizonClub.exe`). The
//! bootstrap carries a place for it (bootstrap/src/main.rs, `ADDRESS`), which the installer
//! fills: a copy of the program taken onto a PC's desktop reads it, and starts the launcher from
//! the share. The program at the share's root needs none: the folder is its own.
//!
//! The place is part of the file: a root program that carries an address is no longer, byte for
//! byte, the file the release's list of hashes names. [`reset`] gives that file back.
//!
//! A root program without its address looks fine on the share, and the copies taken from it onto
//! the PCs' desktops open nothing: so nothing here takes a write for granted ([`write_again`]
//! reads it back), and the launcher makes the address again when it is missing ([`repair`]).
use crate::i18n::{tr, trf};
use std::fs;
use std::path::{Path, PathBuf};

/// The start of the place in the program's bytes.
pub const MARK: [u8; 16] = *b"HorizonClub:root";
/// The most an address takes: UTF-16 units, two bytes each.
pub const UNITS: usize = 1024;
/// The place's length: the mark, the address's length in units, the address.
pub const LENGTH: usize = MARK.len() + 2 + 2 * UNITS;
/// How many times the address is written before it is said not to be ([`write_again`]), a second
/// apart: what holds the file lets go, or holds it for good.
const TRIES: usize = 10;

/// The address a program's file carries, when the installer wrote one.
pub fn carried(program: &[u8]) -> Option<PathBuf> {
    let slot = program.get(place(program).ok()?..)?.get(..LENGTH)?;
    let length = u16::from_le_bytes([slot[MARK.len()], slot[MARK.len() + 1]]) as usize;
    if length == 0 || length > UNITS {
        return None;
    }
    let units: Vec<u16> = slot[MARK.len() + 2..MARK.len() + 2 + 2 * length]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    Some(PathBuf::from(String::from_utf16_lossy(&units)))
}

/// Whether `program` carries `folder`'s address, as Windows spells either: whatever the case,
/// whichever the slash.
pub fn carries(program: &[u8], folder: &Path) -> bool {
    carried(program).is_some_and(|there| same_folder(&there, folder))
}

/// The program with its place as the bootstrap's bytes hold it: the file the release's list of
/// hashes names, whoever wrote an address in. None when the program has no place, or has two.
pub fn reset(program: &[u8]) -> Option<Vec<u8>> {
    let at = place(program).ok()?;
    let mut pristine = program.to_vec();
    pristine[at..at + LENGTH].fill(0xFF);
    pristine[at..at + MARK.len()].copy_from_slice(&MARK);
    Some(pristine)
}

/// Writes `folder`'s address into the program's file at `path`. A program with no place for it
/// (not Horizon Club's root program), or with more than one, is left as it is, and that is the
/// error.
pub fn write_into(path: &Path, folder: &Path) -> Result<(), String> {
    let ready = checked(path, folder)?;
    write(path, &ready)
}

/// Makes sure the program's file at `path` carries `folder`'s address, and leaves the file
/// alone when it does. A file that cannot be replaced just now is asked again, [`TRIES`] times:
/// the share holds it a moment, or an antivirus scans a program just put in place. What counts
/// is what is read back from the file, never what a write said. Why it could not be, when it
/// could not.
pub fn write_again(path: &Path, folder: &Path) -> Result<(), String> {
    let ready = checked(path, folder)?;
    if carries(&ready.program, folder) {
        return Ok(());
    }
    let mut why = None;
    for attempt in 0..TRIES {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        let _ = write(path, &ready).map_err(|said| why = Some(said));
        if fs::read(path).is_ok_and(|program| carries(&program, folder)) {
            return Ok(());
        }
    }
    Err(why.unwrap_or_else(|| {
        trf(
            "{file} does not carry the club folder's address, though it was written there {times} \
             times.",
            &[
                ("file", &path.display().to_string()),
                ("times", &TRIES.to_string()),
            ],
        )
    }))
}

/// The club's folder by the name every PC reaches it by. A mapped drive's letter stands for a
/// share that only the PC where it is mapped knows: the share's own name replaces it
/// (`Z:\Horizon` becomes `\\serveur\partage\Horizon`). A path that names no mapped drive, a
/// share's own name or a folder of this computer, stays as it is.
pub fn every_pc(folder: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(share) = share_of(folder) {
        return share;
    }
    folder.to_path_buf()
}

/// Whether the folder is on a share: its path names the computer that holds it (`\\serveur\…`).
pub fn on_a_share(folder: &Path) -> bool {
    folder.as_os_str().to_string_lossy().starts_with(r"\\")
}

/// Makes sure the root program of the club at `root` carries the club's address, by the name
/// every PC reaches the folder by ([`every_pc`]). For a session that may write in the club's
/// folder: an install whose write did not take is mended at the launcher's next start, and
/// nothing else says it was missing. What cannot be written now is left for the next time.
pub fn repair(root: &Path) {
    let path = root.join(crate::update::BOOTSTRAP);
    let folder = every_pc(root);
    if fs::read(&path).is_ok_and(|program| carries(&program, &folder)) {
        return;
    }
    let _ = write_again(&path, &folder);
}

/// The share a mapped drive's letter stands for, with the rest of the path under it.
#[cfg(windows)]
fn share_of(folder: &Path) -> Option<PathBuf> {
    use windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW;
    let text = folder.as_os_str().to_str()?;
    let bytes = text.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    let drive: Vec<u16> = text[..2].encode_utf16().chain(Some(0)).collect();
    let mut target = vec![0u16; 1024];
    let mut length = target.len() as u32;
    // SAFETY: `drive` ends with a null character, and `target` holds `length` units.
    let code = unsafe { WNetGetConnectionW(drive.as_ptr(), target.as_mut_ptr(), &mut length) };
    // Only a letter mapped now (NO_ERROR) names a share: one mapped once and gone does not.
    if code != 0 {
        return None;
    }
    let end = target
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(target.len());
    Some(under(
        &String::from_utf16_lossy(&target[..end]),
        text.get(3..).unwrap_or_default(),
    ))
}

/// What is under a share: the share's name, which may end in a separator, then the rest.
#[cfg(windows)]
fn under(share: &str, rest: &str) -> PathBuf {
    PathBuf::from(share.trim_end_matches(['\\', '/'])).join(rest)
}

/// Whether two paths name the same folder: the same letters whatever their case, the same
/// separators, the same slash at the end or none.
fn same_folder(one: &Path, other: &Path) -> bool {
    fn plain(path: &Path) -> String {
        path.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    }
    plain(one) == plain(other)
}

/// A program ready to receive an address: its bytes, where the place is, and the address.
struct Ready {
    program: Vec<u8>,
    at: usize,
    units: Vec<u16>,
}

/// What no waiting mends, said before anything is written: whether the program has one place for
/// the address ([`place`]), and whether the address fits in it.
fn checked(path: &Path, folder: &Path) -> Result<Ready, String> {
    let program = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let at = place(&program)?;
    let units: Vec<u16> = folder
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .collect();
    if units.len() > UNITS || units.contains(&0) {
        return Err(trf(
            "The club folder's address is too long to be written into {file}: {most} letters at \
             most.",
            &[
                ("file", &path.display().to_string()),
                ("most", &UNITS.to_string()),
            ],
        ));
    }
    Ok(Ready { program, at, units })
}

/// Replaces the program's file by the same program carrying the address: written beside itself,
/// then renamed over itself.
fn write(path: &Path, ready: &Ready) -> Result<(), String> {
    let mut program = ready.program.clone();
    program[ready.at..ready.at + LENGTH].copy_from_slice(&encoded(&ready.units));
    let part = path.with_extension("part");
    fs::write(&part, &program).map_err(|e| format!("{}: {e}", part.display()))?;
    fs::rename(&part, path).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("{}: {e}", path.display())
    })
}

/// Where the place starts in a program's bytes: the one place in it, whole ([`is_slot`]). The
/// mark alone is not enough: the program's own bytes hold it twice, as the constant it compares
/// the place with, right beside the place.
fn place(program: &[u8]) -> Result<usize, String> {
    let mut found = program
        .windows(LENGTH)
        .enumerate()
        .filter(|(_, window)| is_slot(window))
        .map(|(at, _)| at);
    let at = found.next().ok_or_else(|| {
        trf(
            "{file} has no place for the club folder's address: it is not Horizon Club's root \
             program.",
            &[("file", "HorizonClub.exe")],
        )
    })?;
    if found.next().is_some() {
        return Err(tr(
            "HorizonClub.exe has two places for the club folder's address: none is written.",
        )
        .to_string());
    }
    Ok(at)
}

/// Whether `bytes` are the place as the bootstrap lays it out ([`encoded`]): the mark, then a
/// length and an address, then only what was never written. In a program nobody wrote in, the
/// length itself is what the bootstrap's bytes hold, `0xFF`.
fn is_slot(bytes: &[u8]) -> bool {
    if bytes[..MARK.len()] != MARK {
        return false;
    }
    let length = u16::from_le_bytes([bytes[MARK.len()], bytes[MARK.len() + 1]]) as usize;
    let unwritten = if length <= UNITS {
        MARK.len() + 2 + 2 * length
    } else {
        MARK.len()
    };
    bytes[unwritten..LENGTH].iter().all(|byte| *byte == 0xFF)
}

/// The place as the bootstrap reads it: the mark, the address's length in UTF-16 units, the
/// address, then what was never written.
fn encoded(units: &[u16]) -> [u8; LENGTH] {
    let mut slot = [0xFF; LENGTH];
    slot[..MARK.len()].copy_from_slice(&MARK);
    slot[MARK.len()..MARK.len() + 2].copy_from_slice(&(units.len() as u16).to_le_bytes());
    for (at, unit) in units.iter().enumerate() {
        slot[MARK.len() + 2 + 2 * at..MARK.len() + 4 + 2 * at].copy_from_slice(&unit.to_le_bytes());
    }
    slot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::BOOTSTRAP;

    /// A root program's bytes, as the bootstrap's are laid out: some code, the mark on its own
    /// (the constant the program compares the place with), the place, some more code.
    fn program() -> Vec<u8> {
        let mut bytes = b"MZ a program, with the place in it. ".to_vec();
        bytes.extend_from_slice(&MARK);
        let mut slot = [0xFF; LENGTH];
        slot[..MARK.len()].copy_from_slice(&MARK);
        bytes.extend_from_slice(&slot);
        bytes.extend_from_slice(b" And the rest of the program.");
        bytes
    }

    /// The address the installer writes into the root program is the one read back from it: a
    /// share's, a local folder's, one with accents, a shorter one after a longer one. A file
    /// nobody wrote in carries none.
    #[test]
    fn the_address_written_into_the_root_program_is_the_one_read_from_it() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(BOOTSTRAP);
        fs::write(&path, program()).unwrap();
        assert_eq!(carried(&program()), None, "a file nobody wrote in");
        assert_eq!(carried(b"MZ another program"), None);
        // The last is shorter than the one before it: what is left of the longer one is not read.
        for folder in [
            r"\\serveur\Horizon",
            r"\\file-server.college.edu\clubs\minecraft\Horizon",
            r"C:\Users\Bastien\Documents\Projects\horizon\dist\HorizonClub",
            r"D:\un dossier avec des accents\éèà",
            r"\\serveur\Horizon",
        ] {
            write_into(&path, Path::new(folder)).unwrap();
            let written = fs::read(&path).unwrap();
            assert_eq!(
                carried(&written).as_deref(),
                Some(Path::new(folder)),
                "{folder}"
            );
            // As long as it was: the place is written in, nothing is appended to the program.
            assert_eq!(written.len(), program().len());
            // The file the release names again, whoever wrote in it.
            assert_eq!(reset(&written).as_deref(), Some(program().as_slice()));
        }
        assert_eq!(reset(b"MZ another program"), None);
    }

    /// A program that is not the root program, that has two places, or an address too long:
    /// nothing is written, and the file is left as it was.
    #[test]
    fn a_program_without_one_place_or_a_too_long_address_is_left_as_it_is() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(BOOTSTRAP);
        let share = Path::new(r"\\serveur\Horizon");
        // Not the root program: no place.
        fs::write(&path, b"MZ another program").unwrap();
        assert!(write_into(&path, share).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"MZ another program");
        // Two places.
        let mut twice = program();
        twice.extend_from_slice(&program());
        fs::write(&path, &twice).unwrap();
        assert!(write_into(&path, share).is_err());
        assert_eq!(fs::read(&path).unwrap(), twice);
        // An address too long for the place.
        fs::write(&path, program()).unwrap();
        let long = PathBuf::from(format!(r"\\serveur\{}", "a".repeat(UNITS + 10)));
        assert!(write_into(&path, &long).is_err());
        assert_eq!(fs::read(&path).unwrap(), program());
        // No file there at all.
        assert!(write_into(&root.path().join("elsewhere.exe"), share).is_err());
    }

    /// The address is counted as written when the file carries it, whatever the case the folder
    /// is spelled in and however long since it was written: a file that carries it is left
    /// alone, and one that carries none or another gets it. What no waiting mends is said at
    /// once, without the tries.
    #[test]
    fn a_program_is_asked_again_until_the_file_carries_the_address() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(BOOTSTRAP);
        let share = Path::new(r"\\serveur\Horizon");
        fs::write(&path, program()).unwrap();
        write_again(&path, share).unwrap();
        let written = fs::read(&path).unwrap();
        assert!(carries(&written, share));
        assert!(carries(&written, Path::new(r"\\SERVEUR\Horizon")));
        assert!(!carries(&written, Path::new(r"\\autre\Horizon")));
        // Carrying it already: nothing is written, and no second is waited.
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        let began = std::time::Instant::now();
        write_again(&path, Path::new(r"\\serveur\HORIZON\")).unwrap();
        assert!(began.elapsed() < std::time::Duration::from_millis(500));
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
        assert!(carries(&fs::read(&path).unwrap(), share));
        // Another address, then none: both are written over.
        write_again(&path, Path::new(r"\\autre\Club")).unwrap();
        assert!(carries(
            &fs::read(&path).unwrap(),
            Path::new(r"\\autre\Club")
        ));
        fs::write(&path, program()).unwrap();
        write_again(&path, share).unwrap();
        assert!(carries(&fs::read(&path).unwrap(), share));
        // What no waiting mends: said at once, and the file as it was.
        let began = std::time::Instant::now();
        fs::write(&path, b"MZ another program").unwrap();
        assert!(write_again(&path, share).unwrap_err().contains("no place"));
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!(fs::read(&path).unwrap(), b"MZ another program");
    }

    /// For real, on Windows: a program another holds (as a share or an antivirus does while it
    /// scans a file just put in place) cannot be replaced, and the write that fails is the one
    /// that left the root program without its address. It is asked again until the file can be
    /// had, and then it carries the address.
    #[test]
    #[cfg(windows)]
    fn a_file_held_a_moment_is_written_once_it_is_let_go() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(BOOTSTRAP);
        fs::write(&path, program()).unwrap();
        let share = Path::new(r"\\serveur\Horizon");
        // Held with no sharing but reading: whoever would replace it is refused.
        let (held, wait_held) = std::sync::mpsc::channel();
        let (let_go, wait_go) = std::sync::mpsc::channel();
        let held_path = path.clone();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let held_by = fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(&held_path)
                    .unwrap();
                let _ = held.send(());
                std::thread::sleep(std::time::Duration::from_millis(1500));
                drop(held_by);
                let _ = let_go.send(());
            });
            wait_held.recv().unwrap();
            assert!(
                write_into(&path, share).is_err(),
                "it was replaced while held"
            );
            assert_eq!(fs::read(&path).unwrap(), program());
            write_again(&path, share).unwrap();
            wait_go.recv().unwrap();
        });
        assert!(carries(&fs::read(&path).unwrap(), share));
    }

    /// The launcher mends a root program that carries no address, by the name every PC reaches
    /// the folder by, and leaves one that carries it alone.
    #[test]
    fn the_root_program_gets_its_address_back() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(BOOTSTRAP);
        fs::write(&path, program()).unwrap();
        repair(root.path());
        assert!(carries(&fs::read(&path).unwrap(), root.path()));
        let written = fs::read(&path).unwrap();
        repair(root.path());
        assert_eq!(fs::read(&path).unwrap(), written, "written again");
        // Another folder's address is replaced by this folder's.
        write_into(&path, Path::new(r"\\autre\Club")).unwrap();
        repair(root.path());
        assert!(carries(&fs::read(&path).unwrap(), root.path()));
        // No root program there: nothing is made.
        repair(&root.path().join("nowhere"));
        assert!(!root.path().join("nowhere").join(BOOTSTRAP).exists());
    }

    /// A share's own name and a folder of this computer stay as they are: only a mapped drive's
    /// letter is replaced.
    #[test]
    fn a_share_s_own_name_and_a_local_folder_stay_as_they_are() {
        for folder in [
            r"\\serveur\Horizon",
            r"\\file-server.college.edu\clubs\minecraft\Horizon",
            // The system drive is a drive of this computer, never a share's.
            r"C:\Windows",
        ] {
            assert_eq!(every_pc(Path::new(folder)), PathBuf::from(folder));
        }
    }

    /// Only a path that names a computer is on a share.
    #[test]
    fn only_a_path_that_names_a_computer_is_on_a_share() {
        assert!(on_a_share(Path::new(r"\\serveur\Horizon")));
        assert!(!on_a_share(Path::new(r"Z:\Horizon")));
        assert!(!on_a_share(Path::new(r"C:\Horizon")));
    }

    /// The rest of a path lies under the share's name, whether the name ends in a separator.
    #[test]
    #[cfg(windows)]
    fn the_rest_of_a_path_lies_under_the_share_s_name() {
        assert_eq!(
            under(r"\\serveur\partage", r"Horizon\app"),
            PathBuf::from(r"\\serveur\partage\Horizon\app")
        );
        assert_eq!(
            under(r"\\serveur\partage\", ""),
            PathBuf::from(r"\\serveur\partage")
        );
    }
}
