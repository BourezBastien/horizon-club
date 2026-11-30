//! The game's build: as a release carries it (`core.zip`, since 0.5.0), and as a club folder
//! holds it (`core\<tag>\`). The release holds no file of Minecraft's: the build is Horizon's
//! programs and what its preparer reads beside them, and the game's files are prepared on the
//! supervisor's computer (`club-admin prepare`).
use super::*;

/// The game's program, as a build folder holds it.
pub(crate) fn program() -> &'static str {
    club::client_program_name()
}

/// The newest build a `core` folder holds, by its folder's name ([`club::newer`]).
pub(crate) fn build_in(core: &Path) -> Option<String> {
    fs::read_dir(core)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join(program()).is_file())
        .filter_map(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
        .max_by(|a, b| club::newer(a, b))
}

/// A build named by `--game`: the folder itself, or the one build it holds (a `core` folder).
pub(crate) fn build_within(named: &Path) -> Option<PathBuf> {
    if named.join(program()).is_file() {
        return Some(named.to_path_buf());
    }
    let builds: Vec<PathBuf> = fs::read_dir(named)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join(program()).is_file())
        .collect();
    match builds.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    }
}

/// A build of the first of the `known` club folders of this computer that holds one: where it
/// is, and its tag.
pub(crate) fn in_known(known: &[PathBuf]) -> Option<(PathBuf, String)> {
    known.iter().find_map(|known| {
        build_in(&known.join("core")).map(|tag| (known.join("core").join(&tag), tag))
    })
}

/// Whether the build may go on being used as it lies: its game files are prepared, and its data
/// file is this folder's (one written for another folder is left alone by the game, which then
/// reads its files one by one).
pub(crate) fn ready(tag: &str) -> bool {
    backend::check_prepared(tag) && data_file_usable(&backend::resources(tag))
}

/// Whether `tag` is a name a build's folder takes: a plain one, which cannot leave `core\`.
pub(crate) fn plain(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 64
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && tag != "."
        && tag != ".."
}

/// Unpacks the release's archive of the game into `core`: the archive is one folder, the build's,
/// holding everything; the folder is written under `core\` with all it holds, over what lies
/// there of it already. The build's tag. An archive of another shape (a file outside the build's
/// folder, two builds, a path that climbs or names a drive) is refused, and nothing is written.
pub(crate) fn unpack(archive: &[u8], core: &Path) -> Result<String, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).map_err(|e| {
        trf(
            "The game's archive cannot be read: {error}",
            &[("error", &e.to_string())],
        )
    })?;
    let entries: Vec<(String, String, bool)> = (0..zip.len())
        .map(|index| {
            let entry = zip.by_index(index).map_err(io_error)?;
            // Windows' own tools write a zip's separators as backslashes.
            let name = String::from_utf8_lossy(entry.name_raw()).replace('\\', "/");
            let name = name.trim_end_matches('/');
            let (tag, rest) = match name.split_once('/') {
                Some((tag, rest)) => (tag, rest),
                // The build's folder itself.
                None if entry.is_dir() => (name, ""),
                None => return Err(not_the_game()),
            };
            if !plain(tag) {
                return Err(not_the_game());
            }
            let inside = rest.is_empty()
                || rest.split('/').all(|part| {
                    !part.is_empty() && part != "." && part != ".." && !part.contains(':')
                });
            if !inside {
                return Err(not_the_game());
            }
            Ok((tag.to_owned(), rest.to_owned(), entry.is_dir()))
        })
        .collect::<Result<_, String>>()?;
    let tag = entries
        .first()
        .map(|(tag, ..)| tag.clone())
        .ok_or_else(not_the_game)?;
    if entries.iter().any(|(other, ..)| other != &tag) {
        return Err(not_the_game());
    }
    let root = core.join(&tag);
    for (index, (_, rest, is_dir)) in entries.iter().enumerate() {
        if rest.is_empty() {
            continue;
        }
        let target = root.join(rest);
        if *is_dir {
            fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut file =
            fs::File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        std::io::copy(&mut zip.by_index(index).map_err(io_error)?, &mut file)
            .map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(tag)
}

fn not_the_game() -> String {
    tr("The game's archive is not what it should be: one folder, the game's build.").to_string()
}

/// Where a `core` folder notes the release its newest build came from: the SHA-256 the release's
/// list of hashes gives its archive of the game.
const FROM_RELEASE: &str = "release.txt";

/// The build of a `core` folder to keep as the release's game, so that nothing is downloaded:
/// `held`, its newest build, when the archive it came from is the release's. The release's game
/// was put there by an earlier install of the same release.
pub(crate) fn kept(
    held: Option<&str>,
    noted: Option<&str>,
    release: Option<&str>,
) -> Option<String> {
    match (held, noted, release) {
        (Some(tag), Some(noted), Some(release)) if noted == release => Some(tag.to_owned()),
        _ => None,
    }
}

/// What [`note`] wrote into `core`, when it did.
pub(crate) fn from_release(core: &Path) -> Option<String> {
    fs::read_to_string(core.join(FROM_RELEASE))
        .ok()
        .map(|text| text.trim().to_owned())
}

/// Notes into `core` that its newest build came from the release's archive, of the SHA-256
/// `release` names.
pub(crate) fn note(core: &Path, release: &str) -> Result<(), String> {
    let file = core.join(FROM_RELEASE);
    fs::write(&file, format!("{release}\n")).map_err(|e| format!("{}: {e}", file.display()))
}

fn io_error(error: impl std::fmt::Display) -> String {
    trf(
        "The game's archive cannot be read: {error}",
        &[("error", &error.to_string())],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A build folder holding the game's program.
    fn build(core: &Path, tag: &str) -> PathBuf {
        let path = core.join(tag);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join(program()), "MZ the game").unwrap();
        path
    }

    /// The game is found without asking: what was named, else what the folder already holds,
    /// else what another club folder of this computer holds; never the folder itself twice.
    #[test]
    fn the_game_is_found_by_its_name_then_in_the_folder_then_in_known_club_folders() {
        let root = tempfile::tempdir().unwrap();
        let (folder, other, empty, gone) = (
            root.path().join("folder"),
            root.path().join("other"),
            root.path().join("empty"),
            root.path().join("gone"),
        );
        fs::create_dir_all(&folder).unwrap();
        build(&root.path().join("empty").join("core"), "26.3-20261101");
        let _ = fs::remove_dir_all(&empty);
        build(&other.join("core"), "26.3-20261101");
        build(&other.join("core"), "26.3-20261102");
        // A folder with only a file named like a build is no build.
        fs::create_dir_all(other.join("core").join("26.3-20261130")).unwrap();
        fs::write(
            other.join("core").join("26.3-20261130").join("notes.txt"),
            "x",
        )
        .unwrap();
        let known = vec![gone.clone(), other.join(""), folder.clone()];

        // Nothing anywhere: none.
        assert_eq!(build_in(&folder.join("core")), None);
        assert_eq!(in_known(std::slice::from_ref(&gone)), None);
        // The folder's own game, and the newest build of it.
        build(&folder.join("core"), "26.3-20261101");
        build(&folder.join("core"), "26.3-20261102");
        assert_eq!(build_in(&folder.join("core")), Some("26.3-20261102".into()));
        // Without one, the first known club folder that has the game, its newest build.
        let _ = fs::remove_dir_all(folder.join("core"));
        assert_eq!(
            in_known(&known),
            Some((
                other.join("core").join("26.3-20261102"),
                "26.3-20261102".into()
            ))
        );
        // What was named wins: the build's folder itself, or the one build a folder holds. A
        // folder that is no build is none.
        let named = root.path().join("named");
        fs::create_dir_all(named.join("26.3-20261109")).unwrap();
        assert_eq!(build_within(&named), None);
        build(&named, "26.3-20261109");
        assert_eq!(build_within(&named), Some(named.join("26.3-20261109")));
        assert_eq!(
            build_within(&named.join("26.3-20261109")),
            Some(named.join("26.3-20261109"))
        );
    }

    /// An archive as the release's is made: one folder holding files and folders.
    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            if bytes.is_empty() && name.ends_with('/') {
                zip.add_directory(name.trim_end_matches('/'), options)
                    .unwrap();
            } else {
                zip.start_file(*name, options).unwrap();
                zip.write_all(bytes).unwrap();
            }
        }
        zip.finish().unwrap().into_inner()
    }

    /// The archive's one folder is written under `core\` with all it holds: the build's tag,
    /// and nothing of the archive outside it.
    #[test]
    fn the_games_archive_is_unpacked_under_its_one_folder() {
        let root = tempfile::tempdir().unwrap();
        let core = root.path().join("core");
        fs::create_dir_all(&core).unwrap();
        let zip = archive(&[
            ("club-5-abc1234/", b""),
            ("club-5-abc1234/horizon-client.exe", b"MZ the game"),
            ("club-5-abc1234/tools/a/b.py", b"print('hello')"),
        ]);
        assert_eq!(unpack(&zip, &core).unwrap(), "club-5-abc1234");
        assert_eq!(
            fs::read(core.join("club-5-abc1234").join("horizon-client.exe")).unwrap(),
            b"MZ the game"
        );
        assert_eq!(
            fs::read(core.join("club-5-abc1234/tools/a/b.py")).unwrap(),
            b"print('hello')"
        );
        // Unpacked again over it, it is the same build.
        assert_eq!(unpack(&zip, &core).unwrap(), "club-5-abc1234");
        // Separators as Windows' own tools write them read the same.
        let windows = archive(&[("club-5-abc1234\\tools\\c.rs", b"fn main() {}")]);
        unpack(&windows, &core).unwrap();
        assert!(core.join("club-5-abc1234/tools/c.rs").is_file());
    }

    /// An archive of another shape is refused whole: nothing is written into `core\`.
    #[test]
    fn an_archive_that_is_not_one_build_writes_nothing() {
        for zip in [
            archive(&[("readme.txt", b"no folder at all")]),
            archive(&[
                ("club-5-abc1234/horizon-client.exe", b"MZ"),
                ("club-6-def5678/horizon-client.exe", b"MZ"),
            ]),
            archive(&[("club-5-abc1234/../escape.txt", b"climbs")]),
            archive(&[("club-5-abc1234/tools/../../escape.txt", b"climbs")]),
            archive(&[("club-5-abc1234/C:stream", b"a drive")]),
            archive(&[("../club-5-abc1234/x", b"no")]),
            archive(&[("club-5-abc1234/tools//x", b"an empty step")]),
            archive(&[]),
            b"not a zip".to_vec(),
        ] {
            let root = tempfile::tempdir().unwrap();
            let core = root.path().join("core");
            fs::create_dir_all(&core).unwrap();
            assert!(
                unpack(&zip, &core).is_err(),
                "{:?}",
                String::from_utf8_lossy(&zip)
            );
            assert_eq!(fs::read_dir(&core).unwrap().count(), 0);
        }
    }

    /// Opened again in a folder it installed, the installer keeps the release's game and
    /// downloads nothing; a release whose game differs, or a build put there by hand, is not
    /// kept as the release's.
    #[test]
    fn the_release_s_game_is_kept_when_the_folder_already_holds_it() {
        let root = tempfile::tempdir().unwrap();
        let core = root.path().join("core");
        fs::create_dir_all(&core).unwrap();
        let (hash, other) = ("0123abcd", "ffffffff");
        // Nothing noted: no build is known to be the release's.
        assert_eq!(
            kept(
                Some("club-5-abc1234"),
                from_release(&core).as_deref(),
                Some(hash)
            ),
            None
        );
        note(&core, hash).unwrap();
        assert_eq!(from_release(&core).as_deref(), Some(hash));
        assert_eq!(
            kept(
                Some("club-5-abc1234"),
                from_release(&core).as_deref(),
                Some(hash)
            ),
            Some("club-5-abc1234".into())
        );
        // Another release's archive, or no build in the folder, or a release without a game.
        for (held, release) in [
            (Some("club-5-abc1234"), Some(other)),
            (None, Some(hash)),
            (Some("club-5-abc1234"), None),
        ] {
            assert_eq!(kept(held, from_release(&core).as_deref(), release), None);
        }
    }
}
