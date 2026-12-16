//! The club folder's address: the name by which every PC of the room reaches it ([`every_pc`]).
//! A share is `\\serveur\Horizon` as one PC opens it, and `Z:\Horizon` as another does, with the
//! share mapped to a letter that only this PC knows: the share's own name is everyone's. It is
//! the name the installer installs into, the one the launcher tells the program that sets a PC
//! up, and the one the game's data file remembers the folder by.
//!
//! Until 0.7.0 the installer wrote that address into the root program's file, so that a copy of
//! it taken onto a PC's desktop found the club. Nothing is put on a desktop since 0.7.1, and no
//! program carries an address: the root program is the release's file, byte for byte.
use std::path::{Path, PathBuf};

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

#[cfg(test)]
mod tests {
    use super::*;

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
