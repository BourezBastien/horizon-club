//! `club-admin install`: the installer (docs/school-edition/README.md, « Déployer »).
//!
//! Horizon Club lives once, in a folder: the club's share, where every PC of the room goes, or a
//! folder of a computer for a try. The installer is one file, opened where that folder is to be
//! (or already is). It asks nothing, and leaves nothing to do:
//!
//! - it installs into its own folder (`--root` names another, for a script), by the name every
//!   PC reaches it by ([`share::every_pc`]);
//! - the release's programs are taken beside it when they are there and are the release's, and
//!   downloaded from GitHub otherwise, each checked by its hash: the file alone is enough;
//! - the game comes with the release (`core.zip`): unpacked into `core\`, and its files are
//!   taken from Mojang and prepared ([`prepare`]). Opened again in a folder that holds that
//!   release's game, it keeps it and downloads nothing; a newer release brings its own, which
//!   the club then plays. `--game` names a build, for a script;
//! - the root program is given the folder's address ([`address`]): the copy of it a PC's desktop
//!   holds finds the club from there; its twin in `admin\`, the administration's window's
//!   program, carries it too;
//! - on a share, students are given the rights they need ([`share::let_students_in`]);
//! - the administration's keys are drawn, once ([`draw_keys`]): its master code is shown in the
//!   band at the end, and never again.
//!
//! A failure is said, and the window stays until Enter when nobody asked otherwise: it opens by
//! a double-click, and would close by itself before its last line is read.
use super::*;
use game::{build_in, build_within};
use std::process::{Command, Stdio};

/// `club-admin install`: the exit code.
pub(super) fn run(given: Option<&Path>, game: Option<PathBuf>, yes: bool) -> i32 {
    match install(given, game, yes) {
        Ok(code) => code,
        Err(error) => {
            say!(out::Level::Error, "{error}");
            out::blank();
            out::banner(
                out::Banner::Bad,
                &[tr("The install could not finish.").to_string()],
            );
            if !yes {
                wait_for_enter();
            }
            1
        }
    }
}

fn wait_for_enter() {
    say!(out::Level::Detail, "{}", tr("Press Enter to close."));
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
}

fn install(given: Option<&Path>, game: Option<PathBuf>, yes: bool) -> Result<i32, String> {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    // The folder the program is in is the folder it installs into, by the name every PC
    // reaches it by.
    let folder = share::every_pc(&folder_of(given, &beside));
    say!(
        Level::Title,
        "{}",
        trf(
            "Horizon Club is installed into {folder}.",
            &[("folder", &folder.display().to_string())]
        )
    );
    install_into(&folder, &beside, game, yes)
}

/// Where the installer installs: the folder `--root` names, else the one the program is in. From
/// the `admin\` of a club folder (`club-admin.exe install`), into the club folder: a second
/// Horizon Club inside the first is not what was asked.
fn folder_of(given: Option<&Path>, beside: &Path) -> PathBuf {
    if let Some(given) = given {
        return std::path::absolute(given).unwrap_or_else(|_| given.to_path_buf());
    }
    let in_club_admin = beside
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("admin"))
        && beside
            .parent()
            .is_some_and(|parent| parent.join(config::FILE).is_file());
    if in_club_admin {
        beside.parent().unwrap_or(beside).to_path_buf()
    } else {
        beside.to_path_buf()
    }
}

/// What became of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Game {
    /// In `core\`, under that tag: ready, with a data file of its own.
    There(String),
    /// In `core\` and prepared, but its data file would not be written: the game reads its files
    /// one by one, and starts in minutes.
    Unwritten(String),
    /// In `core\`, but its game files could not be prepared: why.
    Unprepared(String),
    /// Not put in place.
    Later,
}

impl Game {
    /// How the install ended, and the first lines of the band that says it. The root program's
    /// line comes after ([`install_into`]).
    fn band(&self, version: &str) -> (out::Banner, Vec<String>) {
        let version = [("version", version)];
        let (how, head) = match self {
            Game::There(_) => (
                out::Banner::Good,
                trf(
                    "Horizon Club {version} is installed, with no error.",
                    &version,
                )
                .to_string(),
            ),
            Game::Unwritten(_) => (
                out::Banner::Attention,
                trf(
                    "Horizon Club {version} is installed, but its data file could not be \
                     written: the game will take minutes to start.",
                    &version,
                )
                .to_string(),
            ),
            Game::Unprepared(_) => (
                out::Banner::Attention,
                trf(
                    "Horizon Club {version} is installed, but the game's files could not be \
                     prepared.",
                    &version,
                )
                .to_string(),
            ),
            Game::Later => (
                out::Banner::Attention,
                trf(
                    "Horizon Club {version} is installed, but the game is missing.",
                    &version,
                )
                .to_string(),
            ),
        };
        let mut lines = vec![head];
        match self {
            Game::There(_) | Game::Unwritten(_) => (),
            Game::Unprepared(_) => lines
                .push(tr("Open this program again: it goes on from where it stopped.").to_string()),
            Game::Later => lines.push(
                tr(
                    "The release this program comes from carries no game. Open the installer of \
                   the latest release in this folder.",
                )
                .to_string(),
            ),
        }
        (how, lines)
    }
}

/// Installs Horizon Club into `folder`: the release's programs ([`update::setup`]), the folders a
/// club folder holds, `club.toml` when there is none, `managed.txt`, the game ([`put_game`]),
/// the root program's address, the students' rights on a share, and the administration's keys
/// ([`draw_keys`]).
fn install_into(
    folder: &Path,
    beside: &Path,
    game: Option<PathBuf>,
    yes: bool,
) -> Result<i32, String> {
    // Everything the library writes now goes to that folder, by the name every PC reaches it by.
    std::env::set_var("HORIZON_CLUB_ROOT", folder);
    let release = newest_release(beside)?;
    update::setup(folder, &release, beside, &mut |step, line: String| {
        // On its way: an arrow. Checked, in place: a tick.
        out::line(
            match step {
                update::Step::Taking => Level::Step,
                update::Step::Checked | update::Step::Placed => Level::Done,
            },
            &line,
        )
    })?;
    // A program older than the release's tool steps aside: that tool knows what an install is.
    // Once: the tool handed over to finishes the install itself, whatever it would say.
    if update::is_newer(&release.version, backend::VERSION) && std::env::var_os(HANDED).is_none() {
        return hand_over(folder, yes);
    }
    for part in ["core", "online/people"] {
        fs::create_dir_all(folder.join(part))
            .map_err(|e| format!("{}: {e}", folder.join(part).display()))?;
    }
    let file = folder.join(config::FILE);
    if !file.exists() {
        write_atomic(&file, MODEL)?;
        say!(
            Level::Info,
            "{}",
            trf(
                "Wrote {file}: the club's settings are there, its name and its servers. Nothing \
                 in it has to change for students to play.",
                &[("file", &file.display().to_string())],
            )
        );
    }
    let config = config::Config::read(folder).map_err(|e| e.to_string())?;
    let text = managed::text(&config, &resolve_names);
    let rule = club::managed_file();
    write_atomic(&rule, &text)?;
    say!(
        Level::Detail,
        "{}",
        trf("Wrote {file}.", &[("file", &rule.display().to_string())])
    );
    say!(
        Level::Info,
        "{}",
        trf(
            "Installed Horizon Club {version} in {folder}.",
            &[
                ("version", &release.version),
                ("folder", &folder.display().to_string()),
            ],
        )
    );
    let (game, put_now) = put_game(folder, beside, &release, game.as_deref())?;
    // A build put in place now is the one the club plays: a release brings its game with it. One
    // that was already there is, when the build the club would play is not ready.
    if let Game::There(tag) = &game {
        let installed = backend::installed();
        let played = config
            .versions
            .build(&installed)
            .map(str::to_string)
            .or_else(|| installed.first().cloned());
        if played.as_deref() != Some(tag.as_str())
            && (put_now || !played.as_deref().is_some_and(game::ready))
        {
            play(folder, tag)?;
        }
    }
    // The root program carries the folder's address: a copy of it, taken onto a PC's desktop,
    // starts the club from there. A copy of a program that carries none opens nothing, so what
    // was written is read back from the file, and it is said in red when it is not there.
    let root_program = folder.join(update::BOOTSTRAP);
    let addressed = address::write_again(&root_program, folder);
    let file = root_program.display().to_string();
    match &addressed {
        Ok(()) => say!(
            Level::Done,
            "{}",
            trf(
                "{file} carries the club folder's address: copied onto a PC, it starts the club \
                 from there.",
                &[("file", &file)]
            )
        ),
        Err(why) => say!(
            Level::Error,
            "{}",
            trf(
                "{file} carries no address for the club's folder ({why}): a copy of it, on a PC's \
                 desktop, would start nothing. Open this program again when nobody is playing.",
                &[("file", &file), ("why", why)]
            )
        ),
    }
    if share::on_a_share(folder) {
        // Students read the club's folder and write in online\, where their hosted servers are
        // announced. Given when this session may change the rights; the command to give them
        // when it may not.
        if let Err(why) = share::let_students_in(folder) {
            say!(
                Level::Warn,
                "{}",
                trf(
                    "Students could not be given the rights they need in this folder, and other \
                     students will not see the servers hosted here. On the file server, as an \
                     administrator: icacls \"{folder}\" /grant *S-1-5-11:(OI)(CI)(RX) and icacls \
                     \"{folder}\\online\" /grant *S-1-5-11:(OI)(CI)(M) ({why}).",
                    &[("folder", &folder.display().to_string()), ("why", &why),],
                )
            );
        }
    } else {
        say!(
            Level::Warn,
            "{}",
            tr(
                "This folder is on this computer and not on a share: the other PCs of the room \
               will not see it. For the room, open this program in the shared folder."
            )
        );
    }
    // The administration's window's program is the root program under another name, and carries
    // the address too: opened from admin\, or from wherever the supervisor copied it, it opens
    // the administration. Without the address it still opens it from admin\.
    let admin_window = folder.join("admin").join(update::ADMIN_WINDOW);
    let file = admin_window.display().to_string();
    match address::write_again(&admin_window, folder) {
        Ok(()) => say!(
            Level::Done,
            "{}",
            trf(
                "{file} opens the club's administration from the supervisor's session.",
                &[("file", &file)]
            )
        ),
        Err(why) => say!(
            Level::Warn,
            "{}",
            trf(
                "{file} carries no address ({why}): opened from the club's admin\\ folder, it \
                 opens the administration all the same.",
                &[("file", &file), ("why", &why)]
            )
        ),
    }
    // The administration's keys: drawn once, here and now, where only this session writes. The
    // master code is said in the band at the end, and never again. Once they are there, nothing
    // touches them: an install opened again changes no key.
    let keys = draw_keys(folder);
    match &keys {
        KeysDrawn::Drawn(_) => say!(
            Level::Done,
            "{}",
            trf(
                "The administration's keys are drawn in {folder}, closed to the students.",
                &[(
                    "folder",
                    &admin_keys::Keys::at(folder).folder.display().to_string()
                )]
            )
        ),
        KeysDrawn::Kept => say!(
            Level::Detail,
            "{}",
            tr("The administration's keys are already there: nothing of them is changed.")
        ),
        KeysDrawn::Refused(why) => say!(
            Level::Warn,
            "{}",
            trf(
                "The administration's keys were not drawn ({why}). Opened from the supervisor's \
                 session, the administration's window will offer to draw them.",
                &[("why", why)]
            )
        ),
    }
    // The next installer on this computer knows the game may be here.
    club::remember(folder);
    // The last word: a band across the window, green when all is in place, then what is left to
    // do on each PC: the root program there sets the PC up when an administrator opens it. Its
    // path has a line of its own, so that the sentence before it is never pushed off the window.
    let (how, mut band) = ended(&game, addressed.is_ok(), &release.version);
    band.push(
        tr(
            "On each PC of the room, copy this file onto the desktop and open it once with your \
           administrator account.",
        )
        .to_string(),
    );
    band.push(root_program.display().to_string());
    if let KeysDrawn::Drawn(master) = &keys {
        band.push(
            trf(
                "Master code of the administration: {code}. Note it now: it is shown only once, \
                 and it is the only way to open the club again after three codes missed.",
                &[("code", master)],
            )
            .to_string(),
        );
        band.push(
            trf(
                "From your own session, on any PC of the room, open {file}: the code of six \
                 digits of your authenticator application is asked for each time.",
                &[("file", &file)],
            )
            .to_string(),
        );
    }
    out::blank();
    out::banner(how, &band);
    if !yes {
        wait_for_enter();
    }
    // A root program without its address is an install that did not finish: a copy of it, on a
    // PC's desktop, starts nothing.
    Ok(if addressed.is_ok() { 0 } else { 1 })
}

/// How the install ended: the game's band ([`Game::band`]), and never green while the root
/// program carries no address: said there, and what to do.
fn ended(game: &Game, addressed: bool, version: &str) -> (out::Banner, Vec<String>) {
    let (how, mut lines) = game.band(version);
    if !addressed {
        if how == out::Banner::Good {
            // The game's band says the install went with no error: it did not.
            lines[0] = trf(
                "Horizon Club {version} is installed, but its root program carries no address.",
                &[("version", version)],
            )
            .to_string();
        }
        lines.push(
            tr(
                "The copy of it on a PC's desktop would start nothing. Open this program again \
                 when nobody is playing.",
            )
            .to_string(),
        );
    }
    (
        if addressed || how != out::Banner::Good {
            how
        } else {
            out::Banner::Attention
        },
        lines,
    )
}

/// Set in the tool an older installer handed over to ([`hand_over`]): it does not hand over in
/// its turn.
const HANDED: &str = "HORIZON_CLUB_HANDED_OVER";

/// What became of the administration's keys (`admin_keys`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum KeysDrawn {
    /// Drawn by this install: the master code, to show once.
    Drawn(String),
    /// Already there: nothing of them is touched.
    Kept,
    /// Not drawn: why, with what to run by hand.
    Refused(String),
}

/// The administration's keys (`admin_keys::Keys::create`), for a club whose administration was
/// never set up: drawn in a folder closed to the students, for the account that installs. A club
/// that has them keeps them, whoever installs again.
fn draw_keys(folder: &Path) -> KeysDrawn {
    let keys = admin_keys::Keys::at(folder);
    if keys.exists() {
        return KeysDrawn::Kept;
    }
    match keys.create() {
        Ok(first) => match keys.drawn_at_install() {
            Ok(()) => KeysDrawn::Drawn(first.master),
            Err(why) => KeysDrawn::Refused(why),
        },
        Err(why) => KeysDrawn::Refused(why),
    }
}

/// Lets the tool the release just installed, in `admin\`, finish: this program is older than it.
/// That tool's exit code.
fn hand_over(folder: &Path, yes: bool) -> Result<i32, String> {
    say!(
        Level::Info,
        "{}",
        tr("This program is older than the release: the release's own tool finishes the install.")
    );
    // The tool is found by its name, with its folder first in the search path.
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(folder.join("admin")).chain(std::env::split_paths(&inherited)),
    )
    .unwrap_or(inherited);
    let mut command = Command::new("club-admin.exe");
    command
        .arg("install")
        .arg("--root")
        .arg(folder)
        .env("PATH", path)
        .env(HANDED, "1")
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if yes {
        command.arg("--yes");
    }
    let status = command.status().map_err(|e| {
        trf(
            "The release's tool could not be started: {error}.",
            &[("error", &e.to_string())],
        )
    })?;
    Ok(status.code().unwrap_or(1))
}

/// Puts the game in place, without asking anyone, and says whether a build was put there now:
/// that one is the one the club plays. What `named` (`--game`) says, when it is a build; else what
/// the folder holds, when it is the release's own game ([`game::kept`]): nothing is downloaded;
/// else the release's archive ([`game_archive`]), unpacked into `core\`; else, in a release from
/// before 0.5.0, a build of another club folder of this computer ([`game::in_known`]). What is in
/// place is then made ready ([`ready_now`]).
fn put_game(
    folder: &Path,
    beside: &Path,
    release: &update::Release,
    named: Option<&Path>,
) -> Result<(Game, bool), String> {
    let core = folder.join("core");
    if let Some(from) = named.and_then(build_within) {
        let tag = from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !core.join(&tag).join(game::program()).is_file() {
            install_build(&core, &from, Some(tag.clone()))?;
        }
        say!(
            Level::Info,
            "{}",
            trf("The game is in core\\{tag}.", &[("tag", &tag)])
        );
        return Ok((ready_now(&tag), true));
    }
    let held = build_in(&core);
    // The release's list of hashes names its archive of the game: by that line a folder knows
    // whether the release's game is the one it holds.
    let sums = update::sums(release, beside)?;
    let archive = update::listed_hash(&sums, update::CORE);
    if let Some(tag) = game::kept(
        held.as_deref(),
        game::from_release(&core).as_deref(),
        archive.as_deref(),
    ) {
        say!(
            Level::Done,
            "{}",
            trf(
                "core\\{tag} is already there: the game is kept.",
                &[("tag", &tag)]
            )
        );
        return Ok((ready_now(&tag), false));
    }
    if let Some(bytes) = game_archive(release, beside, &sums)? {
        say!(Level::Step, "{}", tr("Putting the game in place…"));
        let tag = game::unpack(&bytes, &core)?;
        if let Some(hash) = &archive {
            game::note(&core, hash)?;
        }
        return Ok((ready_now(&tag), true));
    }
    if let Some(tag) = &held {
        return Ok((ready_now(tag), false));
    }
    if let Some((from, tag)) = game::in_known(&club::known()) {
        say!(
            Level::Step,
            "{}",
            trf(
                "Copying the game from {folder}… It takes a few minutes.",
                &[("folder", &from.display().to_string())]
            )
        );
        match install_build(&core, &from, Some(tag.clone())) {
            Ok(tag) => {
                say!(
                    Level::Info,
                    "{}",
                    trf("The game is in core\\{tag}.", &[("tag", &tag)])
                );
                return Ok((ready_now(&tag), true));
            }
            Err(why) => say!(Level::Error, "{why}"),
        }
    }
    Ok((Game::Later, false))
}

/// The release's archive of the game: the file beside the installer when it is the release's,
/// else downloaded from the release; none when the release carries no game and none is beside.
fn game_archive(
    release: &update::Release,
    beside: &Path,
    sums: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    let name = update::CORE;
    let mine = fs::read(beside.join(name))
        .ok()
        .filter(|bytes| update::verify_file(bytes, sums, name).is_ok());
    if let Some(bytes) = mine {
        say!(
            Level::Done,
            "{}",
            trf("{name}: the file beside the installer.", &[("name", name)])
        );
        return Ok(Some(bytes));
    }
    if release.core.is_none() {
        return Ok(None);
    }
    say!(
        Level::Step,
        "{}",
        trf("{name}: downloading…", &[("name", name)])
    );
    let bytes = update::fetch_file(release, name, sums)?;
    say!(
        Level::Done,
        "{}",
        trf("{name}: checked by its hash.", &[("name", name)])
    );
    Ok(Some(bytes))
}

/// Makes the build in place ready to be played: its files prepared from Mojang when they are not
/// ([`prepare`], which writes its data file too), else its data file written for this folder.
fn ready_now(tag: &str) -> Game {
    if !backend::check_prepared(tag) {
        say!(
            Level::Step,
            "{}",
            trf(
                "Preparing the game's files of core\\{tag}: from Mojang, a few minutes.",
                &[("tag", tag)]
            )
        );
        return match prepare(tag, None, true, None, None) {
            Ok(()) => Game::There(tag.to_owned()),
            Err(why) => {
                say!(Level::Error, "{why}");
                Game::Unprepared(why)
            }
        };
    }
    match data_file(tag) {
        Ok(()) => Game::There(tag.to_owned()),
        Err(why) => {
            say!(Level::Error, "{why}");
            Game::Unwritten(tag.to_owned())
        }
    }
}

/// Makes the club play the build `tag` (`[versions] active` in `club.toml`).
fn play(folder: &Path, tag: &str) -> Result<(), String> {
    let path = folder.join(config::FILE);
    let text = read_club_toml(&path)?;
    let edited = edits::set_active(&text, tag)?;
    write_atomic(&path, &edited)?;
    say!(
        Level::Done,
        "{}",
        trf(
            "core\\{tag} is the build the club plays ([versions] active in club.toml).",
            &[("tag", tag)]
        )
    );
    Ok(())
}

/// The release to install: GitHub's newest; offline, the one whose files sit beside the
/// program, which is the program's own version.
fn newest_release(beside: &Path) -> Result<update::Release, String> {
    match update::newest() {
        Ok(release) => Ok(release),
        Err(error) => {
            let complete = [
                update::LAUNCHER,
                update::BOOTSTRAP,
                update::ADMIN,
                update::SUMS,
            ]
            .iter()
            .all(|name| beside.join(name).is_file());
            if !complete {
                return Err(trf(
                    "The release's files are not beside this program, and GitHub could not be \
                     reached: {error}",
                    &[("error", &error)],
                ));
            }
            Ok(update::Release {
                version: backend::VERSION.into(),
                launcher: String::new(),
                sums: String::new(),
                bootstrap: None,
                admin: None,
                core: None,
            })
        }
    }
}

/// `club.toml` as a club folder starts with it. Every line has a value by default, and the file
/// works as it is: it is there for the supervisor who wants to change the club's name or to add
/// the club's server.
const MODEL: &str = r#"# Horizon Club : la configuration du club. Chaque ligne a une valeur par défaut :
# sans rien changer, le club joue. C'est ici qu'on change le nom du club ou qu'on ajoute le
# serveur du club. Après une modification : rouvrir HorizonClubSetup.exe (il réécrit managed.txt)

[club]
name = "Club Minecraft"          # le titre de la fenêtre
language = "fr"                  # la langue du launcher : "fr" ou "en"
identity = "windows"             # le nom du joueur vient de la session Windows
shared_accounts = []             # sessions Windows que plusieurs élèves partagent : avec l'une
                                 # d'elles, le launcher refuse de jouer et dit pourquoi

# Les serveurs que le club propose, dans cet ordre (facultatif : sans eux, les élèves jouent seuls
# ou sur les serveurs qu'ils hébergent pendant le club) :
# [[servers]]
# name = "Serveur du club"
# address = "mc-club.example.edu"  # un port après les deux points seulement s'il n'est pas 25565

[game]                           # écrit dans les options d'un élève à son premier lancement
render_distance = 8
simulation_distance = 5
max_fps = 60
gui_scale = 2                    # la taille de l'interface : 0 laisse le jeu choisir, sinon 1 à 4

[lan]
open = true                      # un monde peut être ouvert au réseau local

[hosting]                        # la page Serveurs
enabled = true
first_port = 25565               # les serveurs hébergés prennent un port de celui-ci
last_port = 25575
eula_accepted = true             # le responsable accepte l'EULA de Minecraft pour les serveurs hébergés
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// The model the installer writes is a `club.toml` the launcher reads whole, and one that
    /// works with nothing changed: no server, so no server out of reach in the students' list.
    #[test]
    fn the_model_club_toml_is_read_as_it_is_written() {
        let config = config::Config::parse(MODEL).unwrap();
        assert_eq!(config.club.language, config::Language::French);
        assert_eq!(config.game.gui_scale, 2);
        assert!(config.club.shared_accounts.is_empty());
        assert!(config.servers.is_empty(), "{:?}", config.servers);
        assert_eq!(config.hosting.first_port, 25565);
        // An uncommented server is one the supervisor added.
        let model = MODEL.replace('\r', "");
        let with_server = model.replace(
            "# [[servers]]\n# name = \"Serveur du club\"\n# address = \"mc-club.example.edu\"",
            "[[servers]]\nname = \"Serveur du club\"\naddress = \"mc-club.example.edu\"",
        );
        assert_ne!(with_server, model, "the commented server is in the model");
        assert_eq!(
            config::Config::parse(&with_server).unwrap().servers.len(),
            1
        );
    }

    /// The program installs where it is, `--root` elsewhere; from the `admin\` of a club folder,
    /// into the club folder.
    #[test]
    fn it_installs_where_it_is_unless_named_or_in_a_club_s_admin_folder() {
        let root = tempfile::tempdir().unwrap();
        let club = root.path().join("club");
        let admin = club.join("admin");
        fs::create_dir_all(&admin).unwrap();
        // An `admin` folder that is not a club's is a folder like any other.
        assert_eq!(folder_of(None, &admin), admin);
        fs::write(club.join(config::FILE), MODEL).unwrap();
        assert_eq!(folder_of(None, &admin), club);
        assert_eq!(folder_of(None, root.path()), root.path().to_path_buf());
        assert_eq!(
            folder_of(Some(&club), &admin),
            std::path::absolute(&club).unwrap()
        );
    }

    /// How the install ended is said by a band: green only when all is in place; what is missing
    /// is named, and what needs a step says it.
    #[test]
    fn the_band_is_green_only_when_all_is_in_place() {
        let (how, lines) = Game::There("club-5-abc1234".into()).band("0.5.0");
        assert_eq!(how, out::Banner::Good);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("with no error"), "{lines:?}");
        // The game is there, its data file is not: said, and nothing to run.
        let (how, lines) = Game::Unwritten("club-5-abc1234".into()).band("0.5.0");
        assert_eq!(how, out::Banner::Attention);
        assert_eq!(lines.len(), 1, "{lines:?}");
        // What could not be done, or is missing: said with what to do about it.
        for game in [Game::Unprepared("why".into()), Game::Later] {
            let (how, lines) = game.band("0.5.0");
            assert_eq!(how, out::Banner::Attention, "{lines:?}");
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(lines[0].contains("but"), "{lines:?}");
            assert!(
                lines[1].contains("Open this program") || lines[1].contains("Open the installer")
            );
        }
    }

    /// The band is never green while the root program carries no address: what it costs on the
    /// PCs is said, and what to do.
    #[test]
    fn the_band_is_not_green_while_the_root_program_carries_no_address() {
        let (how, lines) = ended(&Game::There("club-14-3567692".into()), true, "0.6.3");
        assert_eq!(how, out::Banner::Good);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let (how, lines) = ended(&Game::There("club-14-3567692".into()), false, "0.6.3");
        assert_eq!(how, out::Banner::Attention);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].contains("carries no address") && !lines[0].contains("with no error"),
            "{lines:?}"
        );
        assert!(lines[1].contains("Open this program again"), "{lines:?}");
        // A band that was not green stays the one it was, the address said after.
        let (how, lines) = ended(&Game::Later, false, "0.6.3");
        assert_eq!(how, out::Banner::Attention);
        assert_eq!(lines.len(), 3, "{lines:?}");
    }

    /// The administration's keys are drawn by the install that finds none, in a folder closed to
    /// the students, and the master code comes back to be shown once; an install opened again
    /// keeps them.
    #[cfg(windows)]
    #[test]
    fn the_install_draws_the_administration_s_keys_once() {
        let root = tempfile::tempdir().unwrap();
        let keys = admin_keys::Keys::at(root.path());
        assert!(!keys.exists());
        let KeysDrawn::Drawn(master) = draw_keys(root.path()) else {
            panic!("the keys are drawn");
        };
        assert_eq!(master.len(), 6);
        assert!(
            keys.drawn_by_installer(),
            "the door asks for that master code the first time"
        );
        assert!(keys.accepts_master(&master));
        assert_eq!(
            admin_keys::closed(&keys.folder, &admin_keys::own_sid().unwrap()),
            admin_keys::Closed::Yes
        );
        assert_eq!(draw_keys(root.path()), KeysDrawn::Kept);
        assert!(keys.accepts_master(&master), "kept as it was");
    }
}
