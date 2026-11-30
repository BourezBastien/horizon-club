//! The club folder's address written into the root program's file (`HorizonClub.exe`). The
//! bootstrap carries a place for it (bootstrap/src/main.rs, `ADDRESS`), which the installer
//! fills: a copy of the program taken onto a PC's desktop reads it, and starts the launcher from
//! the share. The program at the share's root needs none: the folder is its own.
//!
//! The place is part of the file: a root program that carries an address is no longer, byte for
//! byte, the file the release's list of hashes names. [`reset`] gives that file back.
use crate::i18n::{tr, trf};
use std::fs;
use std::path::{Path, PathBuf};

/// The start of the place in the program's bytes.
pub const MARK: [u8; 16] = *b"HorizonClub:root";
/// The most an address takes: UTF-16 units, two bytes each.
pub const UNITS: usize = 1024;
/// The place's length: the mark, the address's length in units, the address.
pub const LENGTH: usize = MARK.len() + 2 + 2 * UNITS;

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
    let mut program = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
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
    program[at..at + LENGTH].copy_from_slice(&encoded(&units));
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
}
