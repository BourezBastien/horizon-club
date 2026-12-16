//! Horizon Club's stable entry point: it lives at the club's root, and it starts the launcher's
//! current version from `app\<version>` beside it. The supervisor publishes a new launcher by
//! adding its folder and changing one line in `app\current.txt`; this executable never changes.
//!
//! It is opened where it is, and put nowhere else: no copy, no shortcut on a PC. Until 0.7.0 the
//! program that sets a PC up copied it to the desktop every account of the PC sees (the installer
//! wrote the club's address into that copy); a PC set up then holds it still, and the next set-up
//! takes it away ([`take_desktop`]).
//!
//! Once per PC, it sets the PC up for the club ([`set_up`]): the firewall lets in the servers
//! students host and stops no program of the club's. That takes an administrator, so an
//! administrator's session is asked, and a student's never. A student's launcher asks again, with
//! this program, at each start of a server until the others can enter (`launcher/src/firewall.rs`).
//!
//! It gives the launcher no arguments: it only goes to the launcher's folder and starts the
//! launcher by its name. The launcher finds the club's folder from its own place.
//!
//! Under the name `HorizonClubAdmin.exe` ([`ADMIN_WINDOW`]), the same program is the
//! administration's: the installer puts it in the `admin\` of the club's folder, and it starts the
//! launcher with `--admin`, the one argument that opens the club's administration. It sets no PC
//! up.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The firewall's rules as Windows keeps them, with the words the launcher says to [`set_up`]:
/// the launcher's own file, which knows what it asks for. More than this program reads of a rule.
#[allow(dead_code)]
#[path = "../../src/firewall_rules.rs"]
mod rules;

/// The launcher's executable inside `app\<version>`.
const LAUNCHER: &str = "HorizonClubLauncher.exe";
/// This program's name, at the club's root (and the name of the copy an earlier version put on
/// the PCs' desktops).
const PROGRAM: &str = "HorizonClub.exe";
/// The same program under the administration's name, in `admin\`.
const ADMIN_WINDOW: &str = "HorizonClubAdmin.exe";
/// The launcher's argument that opens the club's administration.
const ADMINISTRATE: &str = "--admin";
/// The file that says a folder is the club's: its configuration.
const CLUB_FILE: &str = "club.toml";
/// The product's folder in the user's local data: the logs.
const DATA: &str = "HorizonClub";
/// Where a PC's set-up is noted, in the folder every account of the PC shares, and what it says
/// once it is ([`machine::note`]). A PC set up by an earlier program holds another sentence there
/// and is asked again: once for the rules that stopped blocking the club's programs, once for the
/// copy left on the desktop to be taken away.
const NOTE_FILE: &str = "pc-setup.txt";
const NOTE: &str =
    "The firewall lets the hosted servers in on every network and stops no program of the \
     club's; nothing of the club's is on the desktop.\n";

/// The hosted servers' ports, as `club.toml`'s `[hosting]` has them by default, and the port of
/// the LAN discovery.
const FIRST_PORT: u16 = 25565;
const LAST_PORT: u16 = 25575;
const DISCOVERY_PORT: u16 = 4445;
/// The club's builds, and the two programs of a build that listen for the servers students
/// host: the supervisor and the engine it starts ([`stopping`]).
const BUILDS: &str = "core";
const SERVER: &str = "horizon-server.exe";
const CLIENT: &str = "horizon-client.exe";

/// What the programs of the club's root have carried in their bytes since 0.5.0: by it a file
/// under this program's name is known for Horizon Club's, and no other file is taken away
/// ([`take_desktop`]).
const MARK: &[u8; 16] = b"HorizonClub:root";

fn main() {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => fail(&data_dir(), &say(Message::Exe, &[&e.to_string()])),
    };
    let mut arguments = std::env::args_os().skip(1);
    // This program's arguments ([`rules::SET_UP`]), which stop here: it sets the PC up. An
    // administrator's confirmation starts it ([`machine::as_administrator`]), or a server about
    // to start, with what it lacks ([`Asked`]).
    if arguments
        .next()
        .is_some_and(|argument| argument == rules::SET_UP)
    {
        std::process::exit(set_up(&exe, &asked(arguments)));
    }
    // Under the administration's name, this program opens the administration.
    let administration = exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(ADMIN_WINDOW));
    let found = root_of(&exe);
    // A program with no club around it looks for the club in its own folder.
    let own = || exe.parent().map(PathBuf::from).unwrap_or_default();
    // `HORIZON_BOOTSTRAP_WHERE`: says which folder it would start the launcher from, and starts
    // nothing. For a check of a program.
    if std::env::var_os("HORIZON_BOOTSTRAP_WHERE").is_some_and(|set| !set.is_empty()) {
        println!("{}", found.as_deref().unwrap_or(&own()).display());
        return;
    }
    // `HORIZON_BOOTSTRAP_PC`: says whether this PC would be asked to be set up, and why, and
    // starts nothing. `HORIZON_BOOTSTRAP_NO_PC_SETUP`: never asks, here nor in the launcher
    // this starts. Both for a try of a club.
    if std::env::var_os("HORIZON_BOOTSTRAP_PC").is_some_and(|set| !set.is_empty()) {
        println!("{}", pc_report(&exe, found.as_deref().unwrap_or(&own())));
        return;
    }
    let data = data_dir();
    let Some(root) = found else {
        // Said as it is, with what mends it: not as a folder where nothing is installed.
        fail(&data, &say(Message::NoClub, &[&exe.display()]));
    };
    if std::env::var_os("HORIZON_BOOTSTRAP_NO_PC_SETUP").is_none() && !administration {
        pc_setup(&exe, &root, &data);
    }
    let _ = std::fs::create_dir_all(&data);
    let code = match run(&root, &data, administration) {
        Ok(code) => code,
        Err(message) => fail(&data, &message),
    };
    std::process::exit(code);
}

/// The club's folder for the program at `exe`: the one around it ([`club_around`]), by the name
/// every PC reaches it by. None for a program that is in no club's folder.
fn root_of(exe: &Path) -> Option<PathBuf> {
    let beside = exe.parent().map(PathBuf::from).unwrap_or_default();
    club_around(&beside, |folder| {
        folder.join("app").join("current.txt").is_file()
    })
    .map(|root| machine::unmapped(&root))
}

/// The club's folder around the place `beside` a program sits in, where `installed` says a
/// folder is one: that place itself (the root program at the club's root), else the one above
/// it when the place is called `admin` (the administration's program).
fn club_around(beside: &Path, installed: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if installed(beside) {
        return Some(beside.to_path_buf());
    }
    let in_admin = beside
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("admin"));
    in_admin
        .then(|| beside.parent())
        .flatten()
        .filter(|root| installed(root))
        .map(Path::to_path_buf)
}

/// Sets this PC up for the club when someone who can is at the keyboard ([`to_ask`]). A refusal
/// and a confirmation Windows did not get are kept in the log: the club plays all the same, and
/// the next administrator to open the program is asked again.
fn pc_setup(exe: &Path, root: &Path, data: &Path) {
    if !to_ask(on_a_share(root), machine::administrator(), machine::done()) {
        return;
    }
    let asked = say(Message::Ask, &[]);
    log_line(data, &asked);
    if !platform::ask(&asked) {
        log_line(data, &say(Message::Declined, &[]));
        return;
    }
    // What went wrong is said by the program that was started with the administrator's rights:
    // it shows it itself. When Windows' confirmation was refused, nothing is wrong.
    match machine::as_administrator(exe) {
        Ok(0) | Err(machine::CANCELLED) => (),
        Ok(code) => log_line(data, &say(Message::SetUpEnded, &[&code.to_string()])),
        Err(why) => log_line(data, &say(Message::SetUpEnded, &[&why.to_string()])),
    }
}

/// Whether this PC is asked to be set up: the club is on a share (a folder on this computer
/// alone is a try), this session may do it, and it is not done.
fn to_ask(on_share: bool, administrator: bool, done: bool) -> bool {
    on_share && administrator && !done
}

/// Whether the club's folder is on a share, by the name every PC reaches it by.
fn on_a_share(root: &Path) -> bool {
    root.to_string_lossy().starts_with(r"\\")
}

/// What this PC is for the club, a line each: for `HORIZON_BOOTSTRAP_PC`.
fn pc_report(exe: &Path, root: &Path) -> String {
    let (share, administrator, done) =
        (on_a_share(root), machine::administrator(), machine::done());
    let copy = machine::desktop_program().map_or_else(
        || "no folder every account of this PC shares".to_owned(),
        |desktop| match take_desktop(exe, &desktop, true) {
            Ok(Taken::None) => "none".to_owned(),
            Ok(Taken::Gone) => format!("{}: Horizon Club's, to take away", desktop.display()),
            Ok(Taken::Another) => {
                format!("{}: not Horizon Club's, left there", desktop.display())
            }
            Err(why) => why,
        },
    );
    format!(
        "club folder: {}\non a share: {}\nadministrator: {}\nset up: {}\ncopy on the desktop: \
         {}\nasked: {}",
        root.display(),
        yes_no(share),
        yes_no(administrator),
        yes_no(done),
        copy,
        yes_no(to_ask(share, administrator, done)),
    )
}

fn yes_no(yes: bool) -> &'static str {
    if yes {
        "yes"
    } else {
        "no"
    }
}

/// What comes after [`rules::SET_UP`], when it is the launcher that asks ([`asked`]).
#[derive(Default)]
struct Asked {
    /// The programs Windows was told to stop reaching: the rules of the firewall that block
    /// them are taken away first.
    programs: Vec<PathBuf>,
    /// The hosted servers' ports, as the club's file gives them where the launcher is: the
    /// administrator's rights may not reach the club's folder.
    ports: Option<(u16, u16)>,
    /// The club's folder ([`rules::CLUB`]), as the launcher that asks names it: the program
    /// taken onto this computer sits in no club's folder.
    club: Option<PathBuf>,
}

/// [`Asked`] as the launcher writes it after [`rules::SET_UP`]: [`rules::UNBLOCK`] and a
/// program, as many times; [`rules::PORTS`] and the servers' ports; [`rules::CLUB`] and the
/// club's folder. A word without its value names nothing.
fn asked(rest: impl Iterator<Item = std::ffi::OsString>) -> Asked {
    let mut asked = Asked::default();
    let mut rest = rest;
    while let Some(argument) = rest.next() {
        if argument == rules::UNBLOCK {
            asked.programs.extend(rest.next().map(PathBuf::from));
        } else if argument == rules::PORTS {
            asked.ports = rest.next().and_then(|ports| ports.to_str().and_then(range));
        } else if argument == rules::CLUB {
            asked.club = rest.next().map(PathBuf::from);
        }
    }
    asked
}

/// Two ports as one word, `25565-25575`.
fn range(text: &str) -> Option<(u16, u16)> {
    let (first, last) = text.split_once('-')?;
    Some((first.parse().ok()?, last.parse().ok()?))
}

/// Sets this PC up for the club, as tools/school/setup-pc.ps1 does by hand: the firewall lets in
/// the servers students host and the LAN discovery, from the local network only. First go the
/// rules that stop the club's programs ([`stopping`]): Windows wrote them when somebody cancelled
/// its own question, they win over every rule that lets in, and it never asks again. Then the
/// copy an earlier version of this program left on the desktop is taken away
/// ([`take_desktop`]). The PC's set-up is then noted ([`machine::note`]). What went wrong is
/// shown, and is the exit code's 1. `HORIZON_BOOTSTRAP_DRY_RUN`: says what it would do, and does
/// nothing: for a try, since none of it can be done without the administrator's rights.
fn set_up(exe: &Path, asked: &Asked) -> i32 {
    let dry = std::env::var_os("HORIZON_BOOTSTRAP_DRY_RUN").is_some_and(|set| !set.is_empty());
    if !dry && !machine::elevated() {
        return give_up(Message::NotAdministrator, &[]);
    }
    // The club's folder: the one around this program (opened by an administrator), else the one
    // the launcher named, which took this program onto the computer it asked from.
    let root = root_of(exe)
        .or(asked.club.clone())
        .unwrap_or_else(|| exe.parent().map(PathBuf::from).unwrap_or_default());
    let club = std::fs::read_to_string(root.join(CLUB_FILE)).unwrap_or_default();
    let (first, last) = asked.ports.unwrap_or_else(|| ports(&club));
    for (name, program) in stopping(&asked.programs, &root) {
        let command = taken(&name, &program);
        if dry {
            println!("netsh {}", command.join(" "));
            continue;
        }
        // Nothing may be left to take away. The launcher reads the rules again after this
        // program, and says what is still missing; what Windows answered is in this program's
        // log.
        if let Err(why) = netsh(&command) {
            log_line(&data_dir(), &why);
        }
    }
    for command in firewall_rules(first, last, DISCOVERY_PORT) {
        if dry {
            println!("netsh {}", deleted(&command[4]).join(" "));
            println!("netsh {}", command.join(" "));
            continue;
        }
        let _ = netsh(&deleted(&command[4]));
        if let Err(why) = netsh(&command) {
            return give_up(Message::NotSetUp, &[&why]);
        }
    }
    // The copy an earlier version left on the desktop every account of this PC sees goes: the
    // club is opened from its folder, and nothing of it is put on a PC.
    if let Some(desktop) = machine::desktop_program() {
        match take_desktop(exe, &desktop, dry) {
            Ok(Taken::None) => (),
            Ok(Taken::Gone) => {
                if dry {
                    println!("take away {}", desktop.display());
                }
            }
            Ok(Taken::Another) => {
                let said = say(Message::NotOurs, &[&desktop.display()]);
                if dry {
                    println!("{said}");
                } else {
                    log_line(&data_dir(), &said);
                }
            }
            Err(why) => return give_up_said(&why),
        }
    }
    if dry {
        return 0;
    }
    let Some(noted) = machine::noted() else {
        return give_up(Message::NoFolder, &[]);
    };
    if machine::note().is_err() {
        return give_up(Message::NotSetUp, &[&noted.display().to_string()]);
    }
    0
}

/// What became of the copy on the desktop every account of a PC sees ([`take_desktop`]).
#[derive(Debug, PartialEq, Eq)]
enum Taken {
    /// There was none.
    None,
    /// Taken away; said, and not taken, in a dry run.
    Gone,
    /// There still: a file that is not Horizon Club's program.
    Another,
}

/// Takes away from `desktop` the copy of the root program that an earlier version put there. Only
/// a file that is Horizon Club's program goes ([`MARK`]): one of another's, under the same name,
/// is left. The copy cannot go while it is the program being run: that is the error, with what to
/// do; so is a file that stays for any other reason. `dry` says it would, and does nothing.
fn take_desktop(exe: &Path, desktop: &Path, dry: bool) -> Result<Taken, String> {
    let program = match std::fs::read(desktop) {
        Ok(program) => program,
        // The usual case: this PC never held a copy.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Taken::None),
        Err(error) => {
            return Err(say(
                Message::NotTaken,
                &[&desktop.display(), &error.to_string()],
            ))
        }
    };
    if !program.windows(MARK.len()).any(|at| at == MARK.as_slice()) {
        return Ok(Taken::Another);
    }
    if same_file(exe, desktop) {
        return Err(say(Message::CopyRunning, &[&exe.display()]));
    }
    if dry {
        return Ok(Taken::Gone);
    }
    std::fs::remove_file(desktop)
        .map(|_| Taken::Gone)
        .map_err(|error| say(Message::NotTaken, &[&desktop.display(), &error.to_string()]))
}

/// Whether two paths name the same file, whatever the case Windows spells either in.
fn same_file(one: &Path, other: &Path) -> bool {
    one.to_string_lossy()
        .eq_ignore_ascii_case(&other.to_string_lossy())
}

/// The hosted servers' ports, as the club's file gives them: `first_port` and `last_port` of its
/// `[hosting]`. The defaults when the file gives none it can use.
fn ports(club: &str) -> (u16, u16) {
    let mut in_hosting = false;
    let mut ports = (FIRST_PORT, LAST_PORT);
    for line in club.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            in_hosting = line == "[hosting]";
        } else if in_hosting {
            if let Some((key, value)) = line.split_once('=') {
                let value = value.trim().parse::<u16>();
                match (key.trim(), value) {
                    ("first_port", Ok(first)) => ports.0 = first,
                    ("last_port", Ok(last)) => ports.1 = last,
                    _ => (),
                }
            }
        }
    }
    if ports.0 <= ports.1 {
        ports
    } else {
        (FIRST_PORT, LAST_PORT)
    }
}

/// The commands that replace the firewall rules: one for the hosted servers' ports on TCP, one
/// for the LAN discovery on UDP. Inbound, from the local network only, on every kind of network.
/// Windows takes a network it does not know for a public one: on the first club's room, rules for
/// the domain and private networks alone let nobody in, and every server of the room looked
/// offline to everyone but its host.
fn firewall_rules(first: u16, last: u16, discovery: u16) -> Vec<Vec<String>> {
    let rule = |name: &str, protocol: &str, port: String| {
        vec![
            "advfirewall".to_owned(),
            "firewall".to_owned(),
            "add".to_owned(),
            "rule".to_owned(),
            format!("name=Horizon Club - {name}"),
            "dir=in".to_owned(),
            "action=allow".to_owned(),
            "profile=any".to_owned(),
            format!("protocol={protocol}"),
            format!("localport={port}"),
            "remoteip=localsubnet".to_owned(),
        ]
    };
    vec![
        rule("hosted servers", "TCP", format!("{first}-{last}")),
        rule("LAN discovery", "UDP", discovery.to_string()),
    ]
}

/// The command that takes a rule away, so that the one added after it replaces it.
fn deleted(name: &str) -> Vec<String> {
    vec![
        "advfirewall".to_owned(),
        "firewall".to_owned(),
        "delete".to_owned(),
        "rule".to_owned(),
        name.to_owned(),
    ]
}

/// The command that takes away one rule that stops a program: by the name and the program
/// `netsh` knows it by, so that no other rule of the same name goes.
fn taken(name: &str, program: &str) -> Vec<String> {
    vec![
        "advfirewall".to_owned(),
        "firewall".to_owned(),
        "delete".to_owned(),
        "rule".to_owned(),
        format!("name={name}"),
        "dir=in".to_owned(),
        format!("program={program}"),
    ]
}

/// The rules of the firewall that stop the club's programs, to take away first: those of the
/// programs the launcher names, and those of every build in the club's folder it can read, each
/// as the share spells it and as a mapped drive does. The name and the program `netsh` finds a
/// rule by.
fn stopping(named: &[PathBuf], root: &Path) -> Vec<(String, String)> {
    let mut programs: Vec<PathBuf> = named.to_vec();
    if let Ok(builds) = std::fs::read_dir(root.join(BUILDS)) {
        for build in builds.flatten() {
            for program in [SERVER, CLIENT] {
                programs.push(build.path().join(program));
            }
        }
    }
    // In small letters, whatever the case Windows wrote a path in: it keeps the letter of a
    // drive in a capital.
    let names: Vec<String> = programs
        .iter()
        .flat_map(|program| [machine::unmapped(program), program.clone()])
        .map(|program| program.to_string_lossy().to_lowercase())
        .collect();
    let known = |program: &str| names.iter().any(|name| *name == program.to_lowercase());
    let lines = machine::rules();
    let parsed: Vec<rules::Rule> = lines
        .iter()
        .filter_map(|text| rules::Rule::parse(text))
        .collect();
    rules::stopping(&parsed, &known)
        .into_iter()
        .map(|(name, program)| (name.to_owned(), program.to_owned()))
        .collect()
}

/// Runs one command of `netsh`, Windows' own tool for its firewall. What it says when it fails.
fn netsh(arguments: &[String]) -> Result<(), String> {
    let mut command = Command::new("netsh");
    let said = command
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if said.status.success() {
        return Ok(());
    }
    let said = [said.stdout, said.stderr]
        .iter()
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .find(|said| !said.is_empty())
        .unwrap_or_default();
    Err(say(Message::Netsh, &[&arguments.join(" "), &said]))
}

fn run(root: &Path, data: &Path, administration: bool) -> Result<i32, String> {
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
    let status =
        start(&folder, administration).map_err(|e| say(Message::Start, &[&e.to_string()]))?;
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
    let text = std::fs::read_to_string(path)
        .map_err(|e| say(Message::NoCurrent, &[&path.display(), &e.to_string()]))?;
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
/// name, one fixed argument or none, no shell, nothing to read.
fn start(folder: &Path, administration: bool) -> std::io::Result<std::process::ExitStatus> {
    let mut command = Command::new("HorizonClubLauncher.exe");
    if administration {
        command.arg(ADMINISTRATE);
    }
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
    platform::alert(message);
    std::process::exit(1)
}

/// Shows the message, and gives the exit code of what could not be done. Logged where this
/// program's logs go.
fn give_up(message: Message, args: &[&dyn std::fmt::Display]) -> i32 {
    give_up_said(&say(message, args))
}

/// [`give_up`] for a message said already.
fn give_up_said(text: &str) -> i32 {
    log_line(&data_dir(), text);
    platform::alert(text);
    1
}

fn log_line(data: &Path, message: &str) {
    use std::io::Write;
    let path = data.join("bootstrap.log");
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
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
    /// No club's folder around this program.
    NoClub,
    NoCurrent,
    BadCurrent,
    NoLauncher,
    Go,
    Start,
    Exited,
    /// Whether to set this PC up: once, with Windows asking the administrator to confirm.
    Ask,
    Declined,
    SetUpEnded,
    NotAdministrator,
    NoFolder,
    NotSetUp,
    Netsh,
    /// The copy on the desktop is the program being run: it cannot be taken away while it runs.
    CopyRunning,
    /// The copy on the desktop could not be taken away.
    NotTaken,
    /// The file under the program's name on the desktop is not Horizon Club's: it is left.
    NotOurs,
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
            // installer makes the folder; a student shows the line to the supervisor. Why the
            // file could not be read is said: missing, or closed to this session.
            NoCurrent => (
                "Horizon Club n'est pas installé dans ce dossier ({0} : {1}). Le responsable du club doit ouvrir HorizonClubSetup.exe une seule fois, dans le dossier du club.",
                "Horizon Club is not installed in this folder ({0}: {1}). The club's supervisor has to open HorizonClubSetup.exe once, in the club's folder.",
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
            // No club's folder around this program: it is not installed there (the installer
            // has not run), or a copy of it was taken out of the club's folder. What opens the
            // club, and where: a student shows the line to the supervisor.
            NoClub => (
                "Horizon Club n'est pas installé dans ce dossier ({0}). Horizon Club s'ouvre par HorizonClub.exe, dans le dossier du club. Le responsable du club ouvre HorizonClubSetup.exe une seule fois dans ce dossier.",
                "Horizon Club is not installed in this folder ({0}). Horizon Club is opened by HorizonClub.exe, in the club's folder. The club's supervisor opens HorizonClubSetup.exe once in that folder.",
            ),
            CopyRunning => (
                "Horizon Club n'a pas pu enlever la copie de ce programme qui est sur le bureau de tous les comptes ({0}) : c'est elle qui tourne. Dans le dossier du club, ouvrir HorizonClub.exe une fois avec le compte administrateur.",
                "Horizon Club could not take away the copy of this program on the desktop every account sees ({0}): it is the one running. Open HorizonClub.exe in the club's folder once with the administrator's account.",
            ),
            NotTaken => (
                "Horizon Club n'a pas pu enlever le programme du bureau de tous les comptes ({0}) : {1}",
                "Horizon Club could not take the program away from the desktop every account sees ({0}): {1}",
            ),
            NotOurs => (
                "Le fichier {0}, sur le bureau de tous les comptes, n'est pas un programme d'Horizon Club : il est laissé.",
                "The file {0}, on the desktop every account sees, is not a Horizon Club program: it is left.",
            ),
            Ask => (
                "Horizon Club doit régler ce poste une seule fois : laisser entrer les serveurs hébergés par les élèves.\n\nWindows demandera une confirmation.\n\nContinuer ?",
                "Horizon Club has to set this PC up once: let in the servers students host.\n\nWindows will ask you to confirm.\n\nContinue?",
            ),
            Declined => (
                "Le réglage de ce poste a été refusé : les serveurs hébergés depuis ce poste ne seront pas joignables tant qu'un administrateur n'ouvre pas ce programme.",
                "Setting this PC up was declined: servers hosted from this PC will not be reachable until an administrator opens this program.",
            ),
            SetUpEnded => (
                "Le réglage de ce poste s'est arrêté ({0}). Préviens le responsable du club.",
                "Setting this PC up ended short ({0}). Tell the club's supervisor.",
            ),
            NotAdministrator => (
                "Horizon Club n'a pas pu régler ce poste : il faut pour cela un compte administrateur.",
                "Horizon Club could not set this PC up: that takes an administrator's account.",
            ),
            NoFolder => (
                "Horizon Club n'a pas pu régler ce poste : Windows ne donne pas les dossiers communs de cet ordinateur.",
                "Horizon Club could not set this PC up: Windows names no folder every account of this PC shares.",
            ),
            NotSetUp => (
                "Horizon Club n'a pas pu régler ce poste ({0}). Les serveurs hébergés depuis ce poste ne seront pas joignables. Préviens le responsable du club.",
                "Horizon Club could not set this PC up ({0}). Servers hosted from this PC will not be reachable. Tell the club's supervisor.",
            ),
            Netsh => (
                "le pare-feu de Windows n'a pas accepté « netsh {0} » ({1})",
                "Windows' firewall did not take \"netsh {0}\" ({1})",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes of a program of the club's root, as every one since 0.5.0 carries the mark.
    fn ours() -> Vec<u8> {
        let mut bytes = b"MZ a program, with the mark in it. ".to_vec();
        bytes.extend_from_slice(MARK);
        bytes.extend_from_slice(b" And the rest of the program.");
        bytes
    }

    /// A folder for a try, under the temp folder of this computer, under a name of its own.
    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("horizon-club-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The copy an earlier version left on the desktop is taken away when it is Horizon Club's
    /// program; a file of another's under the same name is left, and where there is none nothing
    /// is done. A dry run says it would, and takes nothing. A copy that is the program being run
    /// cannot be taken: it stays, and what is said names what to open.
    #[test]
    fn the_copy_on_the_desktop_is_taken_away_only_when_it_is_horizon_club_s() {
        let pc = scratch("desktop");
        let copy = pc.join(PROGRAM);
        let running = pc.join("elsewhere").join(PROGRAM);
        // No copy there.
        assert_eq!(take_desktop(&running, &copy, false), Ok(Taken::None));
        // A file of another's, under the same name.
        std::fs::write(&copy, b"MZ another program").unwrap();
        assert_eq!(take_desktop(&running, &copy, false), Ok(Taken::Another));
        assert!(copy.is_file(), "a file of another's is left");
        // Horizon Club's program: said in a dry run and left, then taken away.
        std::fs::write(&copy, ours()).unwrap();
        assert_eq!(take_desktop(&running, &copy, true), Ok(Taken::Gone));
        assert!(copy.is_file(), "taken in a dry run");
        assert_eq!(take_desktop(&running, &copy, false), Ok(Taken::Gone));
        assert!(!copy.exists());
        // The copy is the program being run.
        std::fs::write(&copy, ours()).unwrap();
        let said = take_desktop(&copy, &copy, false).unwrap_err();
        assert!(copy.is_file(), "taken while it ran");
        assert!(said.contains("HorizonClub.exe"), "{said}");
        assert!(same_file(&copy, &copy), "the same file");
        assert!(!same_file(&copy, &running));
        let _ = std::fs::remove_dir_all(&pc);
    }

    /// The administration's program sits in the `admin\` of the club's folder: the club is the
    /// one above. A program in an `admin\` of nowhere is not answered for.
    #[test]
    fn the_administration_s_program_opens_the_club_above_its_admin_folder() {
        let club = Path::new(r"\\serveur\Horizon");
        let admin = club.join("admin");
        let installed = |folder: &Path| folder == club;
        assert_eq!(club_around(&admin, installed), Some(club.to_path_buf()));
        assert_eq!(club_around(club, installed), Some(club.to_path_buf()));
        let elsewhere = Path::new(r"C:\Users\Public\Desktop");
        assert_eq!(club_around(&elsewhere.join("admin"), installed), None);
        assert_eq!(club_around(elsewhere, installed), None);
    }

    /// A program with no club around it is said to be one, with what opens the club and where,
    /// in both languages; and why a file could not be read is part of what is said.
    #[test]
    fn a_program_outside_a_club_is_told_where_the_club_is_opened_from() {
        let said = say(
            Message::NoClub,
            &[&r"C:\Users\Public\Desktop\HorizonClub.exe"],
        );
        assert!(said.contains(r"Public\Desktop\HorizonClub.exe"), "{said}");
        for message in [Message::NoClub, Message::CopyRunning] {
            for said in [message.text().0, message.text().1] {
                assert!(said.contains("HorizonClub.exe"), "{said}");
            }
        }
        for said in [Message::NoClub.text().0, Message::NoClub.text().1] {
            assert!(said.contains("HorizonClubSetup.exe"), "{said}");
        }
        // Why the file could not be read is part of what is said.
        let said = say(
            Message::NoCurrent,
            &[&r"\\serveur\app\current.txt", &"refusé"],
        );
        assert!(
            said.contains(if french_ui() {
                r"\\serveur\app\current.txt : refusé"
            } else {
                r"\\serveur\app\current.txt: refusé"
            }),
            "{said}"
        );
    }

    /// A PC is asked to be set up when an administrator opens the program and the PC is not set
    /// up for the club yet: never on a folder that is on this computer alone (a try), never in a
    /// student's session, never twice.
    #[test]
    fn a_pc_is_asked_to_be_set_up_once_by_an_administrator_of_a_share() {
        for (on_share, administrator, done, asked) in [
            (true, true, false, true),
            (true, true, true, false),
            (true, false, false, false),
            (false, true, false, false),
            (false, false, false, false),
        ] {
            assert_eq!(
                to_ask(on_share, administrator, done),
                asked,
                "share {on_share}, administrator {administrator}, done {done}"
            );
        }
        assert!(on_a_share(Path::new(r"\\serveur\Horizon")));
        assert!(!on_a_share(Path::new(r"C:\un dossier\Horizon")));
    }

    /// The hosted servers' ports are the club's own when its file gives them, and the defaults
    /// when it gives none, or ones that cannot be.
    #[test]
    fn the_firewall_lets_in_the_ports_of_the_club_s_file() {
        assert_eq!(ports(""), (25565, 25575));
        assert_eq!(
            ports("[club]\nname = \"Club\"\nfirst_port = 1\n\n[hosting]\nfirst_port = 30001 # a\nlast_port = 30005\n[lan]\nfirst_port = 9\n"),
            (30001, 30005)
        );
        assert_eq!(
            ports("[hosting]\nfirst_port = 20\nlast_port = 10\n"),
            (25565, 25575)
        );
        assert_eq!(ports("[hosting]\nfirst_port = \"20\"\n"), (25565, 25575));
        assert_eq!(ports("[hosting]\nfirst_port = 70000\n"), (25565, 25575));
        // Inbound, from the local network only, on every kind of network.
        assert_eq!(
            firewall_rules(25565, 25575, 4445),
            vec![
                [
                    "advfirewall",
                    "firewall",
                    "add",
                    "rule",
                    "name=Horizon Club - hosted servers",
                    "dir=in",
                    "action=allow",
                    "profile=any",
                    "protocol=TCP",
                    "localport=25565-25575",
                    "remoteip=localsubnet",
                ]
                .map(String::from)
                .to_vec(),
                [
                    "advfirewall",
                    "firewall",
                    "add",
                    "rule",
                    "name=Horizon Club - LAN discovery",
                    "dir=in",
                    "action=allow",
                    "profile=any",
                    "protocol=UDP",
                    "localport=4445",
                    "remoteip=localsubnet",
                ]
                .map(String::from)
                .to_vec(),
            ]
        );
        assert_eq!(
            deleted("name=Horizon Club - LAN discovery"),
            [
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                "name=Horizon Club - LAN discovery"
            ]
            .map(String::from)
            .to_vec()
        );
        // A rule that stops a program goes by its program too: another of the same name stays.
        assert_eq!(
            taken(
                "horizon-server.exe",
                r"\\serveur\core\club-13-1472d80\horizon-server.exe"
            ),
            [
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                "name=horizon-server.exe",
                "dir=in",
                r"program=\\serveur\core\club-13-1472d80\horizon-server.exe"
            ]
            .map(String::from)
            .to_vec()
        );
    }

    /// What the launcher asks for is read from the command line as it wrote it. A word without
    /// its value names nothing.
    #[test]
    fn what_the_launcher_asks_for_is_read_from_the_command_line() {
        use std::ffi::OsString;
        let words = |words: &[&str]| {
            words
                .iter()
                .map(OsString::from)
                .collect::<Vec<OsString>>()
                .into_iter()
        };
        let read = asked(words(&[
            "--unblock",
            r"\\serveur\core\club-13-1472d80\horizon-server.exe",
            "--ports",
            "30001-30005",
            "--unblock",
            r"C:\un dossier\horizon-client.exe",
            "--club",
            r"\\serveur\Horizon",
            "--unblock",
        ]));
        assert_eq!(
            read.programs,
            [
                PathBuf::from(r"\\serveur\core\club-13-1472d80\horizon-server.exe"),
                PathBuf::from(r"C:\un dossier\horizon-client.exe")
            ]
        );
        assert_eq!(read.ports, Some((30001, 30005)));
        assert_eq!(read.club, Some(PathBuf::from(r"\\serveur\Horizon")));
        assert_eq!(asked(words(&["--ports", "nope"])).ports, None);
        assert_eq!(asked(words(&["--club"])).club, None);
        assert_eq!(range("25565-25575"), Some((25565, 25575)));
        assert_eq!(range("25565"), None);
    }

    /// For real, on this machine: the rules are read as Windows keeps them, and reading them
    /// ends. Asked without a place for a rule's name, Windows answered that the call was wrong at
    /// every rule, and nothing stopped the reading.
    #[test]
    #[cfg(windows)]
    fn the_rules_are_read_as_windows_keeps_them_and_reading_them_ends() {
        let (said, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = said.send(crate::machine::rules());
        });
        let rules = heard
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("the rules are still being read");
        let other = rules
            .iter()
            .find(|line| !(line.starts_with("v2.") && line.contains("|Action=")));
        assert!(
            other.is_none(),
            "a line that is no rule: {:?}",
            other.map(String::as_str).unwrap_or("")
        );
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

    fn box_(text: &str, kind: u32) -> i32 {
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (text, caption) = (wide(text), wide("Horizon Club"));
        // Shown in front, so that it is read before the launcher's window comes.
        const MB_SETFOREGROUND: u32 = 0x1_0000;
        const MB_TOPMOST: u32 = 0x4_0000;
        // SAFETY: both strings end with a null character, and the window may be none.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                kind | MB_SETFOREGROUND | MB_TOPMOST,
            )
        }
    }

    /// A message box with an error icon. A release build has no console: this is its only output.
    pub fn alert(text: &str) {
        if cfg!(debug_assertions) {
            eprintln!("{text}");
            return;
        }
        const MB_ICONERROR: u32 = 0x10;
        box_(text, MB_ICONERROR);
    }

    /// The question of setting this PC up: whether to go on. A release build asks; a debug one
    /// has no window to ask in, and goes on with nothing done.
    pub fn ask(text: &str) -> bool {
        if cfg!(debug_assertions) {
            eprintln!("{text}");
            return false;
        }
        const MB_YESNO: u32 = 0x4;
        const MB_ICONQUESTION: u32 = 0x20;
        const IDYES: i32 = 6;
        box_(text, MB_YESNO | MB_ICONQUESTION) == IDYES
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

    pub fn ask(_: &str) -> bool {
        false
    }
}

use platform::french_ui;

/// This PC: who opened the program, what every account of it sees, the rules of its firewall,
/// and starting a program with the administrator's rights. Windows' own interfaces, since this
/// program stands alone.
#[cfg(windows)]
mod machine {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    type Handle = *mut c_void;

    /// Windows' folders: the desktop every account of the PC sees, the data every account shares.
    const COMMON_DESKTOP: i32 = 0x19;
    const COMMON_APPDATA: i32 = 0x23;
    const TOKEN_QUERY: u32 = 0x0008;
    /// What a token says of who opened the program ([`session`]), and of whether it has the
    /// administrator's rights ([`elevated`]).
    const TOKEN_ELEVATION_TYPE: u32 = 18;
    const TOKEN_ELEVATION: u32 = 20;
    /// What a token says of who opened the program when it is no administrator's ([`session`]).
    const NOT_ADMINISTRATOR: u32 = 1;
    /// `ShellExecuteExW`: the process is handed over, says nothing itself, and is waited for.
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x40;
    const SEE_MASK_NOASYNC: u32 = 0x100;
    const SEE_MASK_NO_UI: u32 = 0x400;
    /// `ShellExecuteExW` failed because the confirmation was refused.
    pub const CANCELLED: u32 = 1223;

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn GetTokenInformation(
            token: Handle,
            class: u32,
            information: *mut c_void,
            length: u32,
            needed: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteExW(information: *mut Execute) -> i32;
        fn SHGetFolderPathW(
            window: Handle,
            folder: i32,
            token: Handle,
            flags: u32,
            path: *mut u16,
        ) -> i32;
    }
    #[link(name = "mpr")]
    extern "system" {
        fn WNetGetConnectionW(local: *const u16, remote: *mut u16, length: *mut u32) -> u32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
        fn CoUninitialize();
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            key: Handle,
            name: *const u16,
            options: u32,
            access: u32,
            opened: *mut Handle,
        ) -> i32;
        fn RegEnumValueW(
            key: Handle,
            at: u32,
            name: *mut u16,
            name_len: *mut u32,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u16,
            len: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: Handle) -> i32;
    }

    /// `RegOpenKeyExW`'s key of the whole computer, the right to read a key, and what
    /// `RegEnumValueW` says when a line is longer than the place given it.
    const LOCAL_MACHINE: Handle = 0x8000_0002usize as Handle;
    const KEY_READ: u32 = 0x0002_0019;
    const MORE_DATA: i32 = 234;

    /// `CoInitializeEx`: one thread's apartment, without OLE's talks between windows.
    const APARTMENT_THREADED: u32 = 0x2;
    const DISABLE_OLE1DDE: u32 = 0x4;

    /// `SHELLEXECUTEINFOW`, field by field as Windows lays it out.
    #[repr(C)]
    struct Execute {
        size: u32,
        mask: u32,
        window: Handle,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
        instance: Handle,
        id_list: Handle,
        class: *const u16,
        key: Handle,
        hotkey: u32,
        icon: Handle,
        process: Handle,
    }

    /// A folder of every account of this PC: its path in Windows' units, or none when Windows
    /// names none.
    fn folder(which: i32) -> Option<PathBuf> {
        let mut path = [0u16; 260];
        // SAFETY: `path` has room for the 260 units a path takes here, and the window, the
        // account and the flags are none.
        let found = unsafe {
            SHGetFolderPathW(
                std::ptr::null_mut(),
                which,
                std::ptr::null_mut(),
                0,
                path.as_mut_ptr(),
            )
        };
        (found == 0).then(|| wide(&path))
    }

    /// A path Windows wrote in UTF-16 units, up to its null character.
    fn wide(units: &[u16]) -> PathBuf {
        use std::os::windows::ffi::OsStringExt;
        let end = units
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(units.len());
        PathBuf::from(std::ffi::OsString::from_wide(&units[..end]))
    }

    fn zeroed(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// The same folder by the name every PC reaches it by: a mapped drive's letter is this
    /// session's, the share's own path is everyone's (`Z:\Horizon` is `\\serveur\Horizon`).
    pub fn unmapped(folder: &Path) -> PathBuf {
        let text = folder.to_string_lossy();
        let Some(letter) = text.get(..2) else {
            return folder.to_path_buf();
        };
        if !letter.ends_with(':') || !letter.as_bytes()[0].is_ascii_alphabetic() {
            return folder.to_path_buf();
        }
        let mut remote = [0u16; 1024];
        let mut length = remote.len() as u32;
        let local: Vec<u16> = std::ffi::OsStr::new(letter)
            .encode_wide()
            .chain(Some(0))
            .collect();
        // SAFETY: `local` ends with a null character, and `remote` is as long as `length` says.
        let found = unsafe { WNetGetConnectionW(local.as_ptr(), remote.as_mut_ptr(), &mut length) };
        if found != 0 {
            return folder.to_path_buf();
        }
        let rest = text.get(3..).unwrap_or("").trim_start_matches(['\\', '/']);
        if rest.is_empty() {
            wide(&remote)
        } else {
            wide(&remote).join(rest)
        }
    }

    /// What Windows says of this process's token for `class`, which it answers with one number.
    /// None when it says nothing.
    fn asked_of_token(class: u32) -> Option<u32> {
        let mut token: Handle = std::ptr::null_mut();
        // SAFETY: the process is this one, the access is reading, and `token` takes the handle
        // `OpenProcessToken` gives, which is closed after.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut said = 0u32;
            let mut needed = 0u32;
            let found = GetTokenInformation(
                token,
                class,
                (&mut said as *mut u32).cast(),
                u32::BITS / 8,
                &mut needed,
            );
            CloseHandle(token);
            (found != 0).then_some(said)
        }
    }

    /// Who opened the program ([`NOT_ADMINISTRATOR`], or an administrator's).
    fn session() -> Option<u32> {
        asked_of_token(TOKEN_ELEVATION_TYPE)
    }

    /// Whether an administrator opened the program: one whose rights Windows holds back counts,
    /// since Windows can ask them to confirm. So does one whose rights Windows never holds back
    /// ([`elevated`]).
    pub fn administrator() -> bool {
        elevated() || session().is_some_and(|kind| kind != NOT_ADMINISTRATOR)
    }

    /// Whether the program runs with the administrator's rights. Read from the token itself, not
    /// from who opened the program: where Windows never asks (its `EnableLUA` is off, as on a
    /// GitHub runner), an administrator's token says no kind and has the rights.
    pub fn elevated() -> bool {
        asked_of_token(TOKEN_ELEVATION).is_some_and(|rights| rights != 0)
    }

    /// Where the copy of this program that an earlier version put on the desktop every account
    /// of the PC sees would be ([`super::take_desktop`]).
    pub fn desktop_program() -> Option<PathBuf> {
        folder(COMMON_DESKTOP).map(|desktop| desktop.join(PROGRAM))
    }

    /// Where the PC's set-up is noted, for every account of the PC.
    pub fn noted() -> Option<PathBuf> {
        folder(COMMON_APPDATA).map(|data| data.join(DATA).join(NOTE_FILE))
    }

    /// Notes that this PC was set up as it stands: a PC set up by an earlier program (before the
    /// rules let the servers in on every network and stopped blocking the club's programs; while
    /// the program was copied to the desktop) holds another sentence there, and is asked again.
    pub fn note() -> std::io::Result<()> {
        let file = noted().ok_or_else(|| std::io::Error::other("no folder of every account"))?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, NOTE)
    }

    /// Whether this PC was set up for the club as it stands: the set-up noted as this program
    /// notes it.
    pub fn done() -> bool {
        noted()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .is_some_and(|noted| noted == NOTE)
    }

    /// The rules of Windows' firewall as it keeps them ([`crate::rules::WHERE`]), one line each:
    /// every account may read them. Nothing when they cannot be.
    pub fn rules() -> Vec<String> {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<u16> = std::ffi::OsStr::new(crate::rules::WHERE)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut key: Handle = std::ptr::null_mut();
        let mut rules = Vec::new();
        // SAFETY: `path` ends with a null character, and `key` takes the handle `RegOpenKeyExW`
        // gives, which is closed after.
        unsafe {
            if RegOpenKeyExW(LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) != 0 {
                return rules;
            }
            // A place for a value's name, as long as the registry lets one be: asked without it,
            // Windows answers that the call is wrong at every rule (seen on Windows 11: 87).
            let mut name = [0u16; 16384];
            let mut data = [0u16; 8192];
            let mut at = 0;
            loop {
                let mut name_length = name.len() as u32;
                let mut bytes = std::mem::size_of_val(&data) as u32;
                let found = RegEnumValueW(
                    key,
                    at,
                    name.as_mut_ptr(),
                    &mut name_length,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    data.as_mut_ptr(),
                    &mut bytes,
                );
                match found {
                    0 => rules.push(
                        String::from_utf16_lossy(&data[..bytes as usize / 2])
                            .trim_end_matches('\0')
                            .to_owned(),
                    ),
                    // A longer line: left out.
                    MORE_DATA => (),
                    // No value is left, or none more can be read: never asked forever.
                    _ => break,
                }
                at += 1;
            }
            RegCloseKey(key);
        }
        rules
    }

    /// Starts this program again with the administrator's rights, which Windows asks whoever
    /// opened it to confirm, to set the PC up ([`super::set_up`]), and waits for it. The code it
    /// ended with; when it could not be started, Windows' reason (the confirmation was refused).
    pub fn as_administrator(exe: &Path) -> Result<i32, u32> {
        let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let (verb, parameters) = (zeroed("runas"), zeroed(rules::SET_UP));
        let mut information = Execute {
            size: std::mem::size_of::<Execute>() as u32,
            mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_NO_UI,
            window: std::ptr::null_mut(),
            verb: verb.as_ptr(),
            file: file.as_ptr(),
            parameters: parameters.as_ptr(),
            directory: std::ptr::null_mut(),
            show: 1,
            instance: std::ptr::null_mut(),
            id_list: std::ptr::null_mut(),
            class: std::ptr::null_mut(),
            key: std::ptr::null_mut(),
            hotkey: 0,
            icon: std::ptr::null_mut(),
            process: std::ptr::null_mut(),
        };
        // The shell's parts `ShellExecuteExW` may call upon are set up first: one thread's
        // apartment, without OLE's talks between windows. A result from zero up is a set-up to
        // undo after; below it, this thread was set up another way, and is left alone.
        // SAFETY: nothing is reserved.
        let set_up_done = unsafe {
            CoInitializeEx(std::ptr::null_mut(), APARTMENT_THREADED | DISABLE_OLE1DDE) >= 0
        };
        // SAFETY: `information` is as large as it says, its strings end with a null character,
        // and they all outlive the call.
        if unsafe { ShellExecuteExW(&mut information) } == 0 {
            // SAFETY: reads the last error of this thread, and undoes what was set up.
            let reason = unsafe {
                let reason = GetLastError();
                if set_up_done {
                    CoUninitialize();
                }
                reason
            };
            return Err(reason);
        }
        let process = information.process;
        // SAFETY: `process` is the handle `ShellExecuteExW` gave, open as long as it is not
        // closed, which is after the wait and the reading.
        unsafe {
            WaitForSingleObject(process, u32::MAX);
            let mut code = 0u32;
            GetExitCodeProcess(process, &mut code);
            CloseHandle(process);
            if set_up_done {
                CoUninitialize();
            }
            Ok(code as i32)
        }
    }
}

#[cfg(not(windows))]
mod machine {
    use super::*;
    use std::io;

    pub const CANCELLED: u32 = 1223;

    pub fn unmapped(folder: &Path) -> PathBuf {
        folder.to_path_buf()
    }

    pub fn administrator() -> bool {
        false
    }

    pub fn elevated() -> bool {
        false
    }

    pub fn desktop_program() -> Option<PathBuf> {
        None
    }

    pub fn noted() -> Option<PathBuf> {
        None
    }

    pub fn note() -> io::Result<()> {
        Err(io::Error::other("not this system"))
    }

    pub fn done() -> bool {
        false
    }

    pub fn as_administrator(_: &Path) -> Result<i32, u32> {
        Err(0)
    }

    pub fn rules() -> Vec<String> {
        Vec::new()
    }
}
