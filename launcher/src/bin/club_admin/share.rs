//! The club's folder as every PC of the room reaches it, and what the students need to be allowed
//! in it. The folder is on a share: `\\serveur\Horizon` as one PC opens it, `Z:\Horizon` as
//! another does, with the share mapped to a letter. The installer installs into it, the game's
//! data file remembers it, and the launcher names it to the program that sets a PC up: all want
//! the one name every PC knows, the share's own.
use super::*;
use std::process::{Command, Stdio};

/// The club's folder by the name every PC reaches it by
/// ([`horizon_launcher::address::every_pc`]).
pub(crate) fn every_pc(folder: &Path) -> PathBuf {
    horizon_launcher::address::every_pc(folder)
}

/// Whether the folder is on a share ([`horizon_launcher::address::on_a_share`]).
pub(crate) fn on_a_share(folder: &Path) -> bool {
    horizon_launcher::address::on_a_share(folder)
}

/// What students need in the club's folder on its share: to read it all, and to write in
/// `online\` alone, where the servers they host are announced. It is given to every account that
/// signs in on the network ("Authenticated Users", the same account on every language of
/// Windows), and nothing is taken from anyone: an administrator who closed the folder keeps it
/// closed to whom they chose. `Err` says why, when this session may not change the rights.
pub(crate) fn let_students_in(folder: &Path) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = folder;
        Ok(())
    }
    #[cfg(windows)]
    {
        grant(folder, "RX")?;
        grant(&folder.join("online"), "M")
    }
}

/// One right given to the students on a folder, which folders and files below it inherit
/// (`(OI)(CI)`): `RX` to read, `M` to change.
#[cfg(windows)]
fn grant(folder: &Path, rights: &str) -> Result<(), String> {
    let rule = format!("*S-1-5-11:(OI)(CI)({rights})");
    let output = Command::new("icacls")
        .arg(folder)
        .arg("/grant")
        .arg(&rule)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = format!(
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Err(format!(
        "icacls {} /grant {}: {}",
        folder.display(),
        rule,
        said.trim()
    ))
}
