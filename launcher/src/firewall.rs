//! Windows' firewall for a PC of the club that hosts a server. The servers students host are
//! reached through the ports of the club's `[hosting]`, and Windows' firewall lets nobody in
//! unless a rule says so: the program that sets a PC up makes the rules
//! (`launcher/bootstrap/src/main.rs`), with an administrator.
//!
//! Windows asks its own question once per program, "Allow access" or "Cancel". A student who
//! cancels it (for a standard account, Cancel is the only answer at hand) leaves a rule that
//! *stops* the program: it wins over the club's rules, and Windows never asks again. So, before
//! anything listens, at each start of a server, the rules are read
//! ([`crate::firewall_rules`]: every account may read them), and when the others still cannot
//! enter, whoever is at the keyboard is asked again, with the administrator's rights Windows
//! asks them to confirm. The question comes back each time, until it is answered yes.
//!
//! The same program puts the club's root program on the desktop every account of the PC sees,
//! with its address and its icon. Before a server starts, that copy is looked for too
//! ([`desktop_holds`]): missing, or not the club's, and the same question is asked again, for
//! a club on a share as the firewall is.

#[cfg(any(windows, test))]
use crate::firewall_rules::Rule;
#[cfg(any(windows, test))]
use std::path::{Path, PathBuf};

/// Before a hosted server of the build `tag` runs ([`crate::servers::let_in`]): every kind of
/// network lets the servers' ports in, and nothing stops the programs that listen. When not,
/// whoever is at the keyboard is asked, and the rules are read again. Said in `line`, as the
/// job's other words are, which pass with its progress bar: so, while the others still cannot
/// enter, the sentence that says why goes to `kept`, to stay on the page while the server runs
/// (None once they can), for a student to show an adult. Nothing is asked while the servers
/// stay on this computer alone, as a try's do.
pub fn let_servers_in(tag: &str, line: &dyn Fn(String), kept: &dyn Fn(Option<String>)) {
    #[cfg(windows)]
    windows::ask(tag, line, kept);
    #[cfg(not(windows))]
    let _ = (tag, line, kept);
}

/// Whether the hosted servers can be reached by the rules as Windows wrote them
/// ([`firewall_rules::open`]), for the programs that listen, whatever the case of their paths
/// ([`spellings`]).
#[cfg(any(windows, test))]
fn judged(rules: &[String], programs: &[PathBuf], ports: (u16, u16)) -> bool {
    let names: Vec<String> = programs
        .iter()
        .flat_map(|program| spellings(program.as_path()))
        .collect();
    // Windows keeps a path as it is spelled, the letter of a drive in a capital.
    let known = |program: &str| {
        let spelled = program.to_lowercase();
        names.iter().any(|name| name.as_str() == spelled)
    };
    let parsed: Vec<Rule> = rules.iter().filter_map(|text| Rule::parse(text)).collect();
    crate::firewall_rules::open(&parsed, &known, ports.0, ports.1)
}

/// How a program that listens is named to a rule, in small letters: as the launcher reaches it,
/// and by the share a mapped drive stands for as well as by its letter.
#[cfg(any(windows, test))]
fn spellings(program: &Path) -> Vec<String> {
    let mut names = vec![program.to_string_lossy().to_lowercase()];
    names.extend(unmapped(program).map(|share| share.to_lowercase()));
    names
}

/// The share the mapped drive at the start of `program` stands for, with the rest of the path
/// under it; none for any other path, and for a letter mapped to no share.
#[cfg(windows)]
fn unmapped(program: &Path) -> Option<String> {
    use windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW;
    let text = program.to_str()?;
    if text.len() < 3 || !text.as_bytes()[0].is_ascii_alphabetic() || &text[1..3] != r":\" {
        return None;
    }
    let drive: Vec<u16> = text[..2].encode_utf16().chain(Some(0)).collect();
    let mut target = [0u16; 1024];
    let mut length = target.len() as u32;
    // SAFETY: `drive` ends with a null character, and `target` holds `length` units.
    let found = unsafe { WNetGetConnectionW(drive.as_ptr(), target.as_mut_ptr(), &mut length) };
    if found != 0 {
        return None;
    }
    let end = target
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(target.len());
    Some(String::from_utf16_lossy(&target[..end]) + &text[2..])
}

#[cfg(all(not(windows), test))]
fn unmapped(_: &Path) -> Option<String> {
    None
}

/// Whether the desktop every account of a PC sees holds the club's program: the copy there
/// (`copy`, when there is one) carries the address the root program (`root`) carries. Said when
/// it does not: which of the two is wrong, and what mends it. A root program that carries no
/// address is the installer's to mend, and no administrator's.
#[cfg(any(windows, test))]
fn desktop_holds(
    root: &[u8],
    copy: Option<&[u8]>,
    root_file: &Path,
    copy_file: &Path,
) -> Result<(), String> {
    use crate::address;
    use crate::i18n::trf;
    let Some(folder) = address::carried(root) else {
        return Err(trf(
            "{file} carries no address for the club's folder: a copy of it on a PC's desktop \
             starts nothing. Open HorizonClubSetup.exe once more in the club's folder.",
            &[("file", &root_file.display().to_string())],
        ));
    };
    match copy {
        Some(copy) if address::carries(copy, &folder) => Ok(()),
        Some(_) => Err(trf(
            "{file} is the program of another club: an administrator's yes puts this club's \
             there. The question comes back each time a server starts.",
            &[("file", &copy_file.display().to_string())],
        )),
        None => Err(trf(
            "{file} is not on the desktop of every account of this PC yet: that takes an \
             administrator's yes. The question comes back each time a server starts.",
            &[("file", &copy_file.display().to_string())],
        )),
    }
}

/// What is still missing of a PC's set-up, once whoever was at the keyboard was asked: nothing
/// (`None`) when the others can enter and the desktop of every account holds the club's program;
/// else the sentences that say it, to stay on the page while the server runs, for a student to
/// show an adult. `desktop` says which program is wrong, when one is ([`desktop_holds`]).
#[cfg(any(windows, test))]
fn still_missing(entered: bool, desktop: Result<(), String>) -> Option<String> {
    let mut said = Vec::new();
    if !entered {
        said.push(
            crate::i18n::tr(
                "The firewall still keeps them out: the other students cannot join the servers \
                 this PC hosts until an administrator says yes. The question comes back each \
                 time a server starts.",
            )
            .to_owned(),
        );
    }
    said.extend(desktop.err());
    (!said.is_empty()).then(|| said.join(" "))
}

/// What asks, on Windows.
#[cfg(windows)]
mod windows {
    use super::judged;
    use super::{desktop_holds, still_missing};
    use crate::firewall_rules;
    use crate::i18n::{tr, trf};
    use std::path::{Path, PathBuf};

    /// The folder of the launcher's data where the program that sets a PC up is taken before it
    /// is run with the administrator's rights.
    const TAKEN: &str = "pc-setup";

    /// [`super::let_servers_in`].
    pub(super) fn ask(tag: &str, line: &dyn Fn(String), kept: &dyn Fn(Option<String>)) {
        if trying() || !asking() {
            return;
        }
        let Some((programs, ports)) = listeners(tag) else {
            return;
        };
        // What the program that sets a PC up does, as it stands before anyone is asked: the
        // others can enter, and the desktop of every account holds the club's program.
        let read = rules();
        let entered = || {
            read.as_ref()
                .is_ok_and(|rules| judged(rules, &programs, ports))
        };
        let desktop = on_desktop();
        if entered() && desktop.is_ok() {
            kept(None);
            return;
        }
        if let Err(why) = &desktop {
            line(why.clone());
        }
        if !entered() {
            match &read {
                Ok(_) => line(
                    tr(
                        "Windows' firewall keeps the other students out of the servers this PC \
                         hosts. Whoever can open it is asked to.",
                    )
                    .to_owned(),
                ),
                // Nothing can say whether they can enter: said, and kept after. The desktop is
                // seen to all the same.
                Err(why) => line(
                    trf(
                        "The firewall of this PC could not be read ({error}): nothing can say \
                         whether the other students can enter its servers.",
                        &[("error", why)],
                    )
                    .to_owned(),
                ),
            }
        }
        if read.is_err() && desktop.is_ok() {
            kept(still_missing(false, desktop));
            return;
        }
        let asked = ask_administrator(&programs, ports);
        if let Err(why) = &asked {
            line(why.clone());
        }
        // Windows writes the rules it was given a moment after it took them: they are waited
        // for when the program ran, and read once when nothing did.
        let open = match &asked {
            Err(_) => entered(),
            Ok(()) => (0..25).any(|_| {
                let open = rules().is_ok_and(|rules| judged(&rules, &programs, ports));
                if !open {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                open
            }),
        };
        // The desktop's program is read again when the program ran: what a write said is never
        // taken for what the file holds.
        let desktop = if asked.is_ok() { on_desktop() } else { desktop };
        match still_missing(open, desktop) {
            None => {
                line(
                    tr(
                        "The firewall now lets the other students in, and the program is on the \
                         desktop every account sees.",
                    )
                    .to_owned(),
                );
                kept(None);
            }
            Some(said) => {
                line(said.clone());
                kept(Some(said));
            }
        }
    }

    /// Whether the desktop every account of this PC sees holds the club's program
    /// ([`super::desktop_holds`]): its own root program's file against the copy. A folder of
    /// this computer alone is a try: no desktop of the room's PCs holds its program, and nothing
    /// is asked for one.
    fn on_desktop() -> Result<(), String> {
        let root = crate::club::root();
        if !crate::address::on_a_share(&crate::address::every_pc(&root)) {
            return Ok(());
        }
        let at_root = root.join(crate::update::BOOTSTRAP);
        let mine = std::fs::read(&at_root).map_err(|error| {
            trf(
                "{file} cannot be read ({error}).",
                &[
                    ("file", &at_root.display().to_string()),
                    ("error", &error.to_string()),
                ],
            )
        })?;
        let copy = desktop_folder()
            .map(|desktop| desktop.join(crate::update::BOOTSTRAP))
            .ok_or_else(|| {
                tr(
                    "Windows names no folder every account of this PC shares: the program cannot \
                    be put on their desktop.",
                )
                .to_owned()
            })?;
        desktop_holds(&mine, std::fs::read(&copy).ok().as_deref(), &at_root, &copy)
    }

    /// The desktop every account of this PC sees.
    fn desktop_folder() -> Option<PathBuf> {
        use windows_sys::Win32::UI::Shell::{SHGetFolderPathW, CSIDL_COMMON_DESKTOPDIRECTORY};
        let mut path = [0u16; 260];
        // SAFETY: `path` has room for the 260 units a path takes here, and the window, the
        // account and the flags are none.
        let found = unsafe {
            SHGetFolderPathW(
                std::ptr::null_mut(),
                CSIDL_COMMON_DESKTOPDIRECTORY as i32,
                std::ptr::null_mut(),
                0,
                path.as_mut_ptr(),
            )
        };
        let end = path
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(path.len());
        (found == 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..end])))
    }

    /// The programs that listen for a hosted server of the build `tag`: its supervisor and the
    /// engine it starts, where the club keeps the build. And the ports the club gives its
    /// servers. None without the club's file.
    fn listeners(tag: &str) -> Option<(Vec<PathBuf>, (u16, u16))> {
        let config = crate::config::Config::load().ok()?;
        let build = crate::backend::version_dir(tag);
        Some((
            vec![
                build.join(crate::servers::PROGRAM),
                build.join(crate::backend::CLIENT),
            ],
            (config.hosting.first_port, config.hosting.last_port),
        ))
    }

    /// The rules of Windows' firewall as it keeps them
    /// ([`firewall_rules::WHERE`]); why, when they cannot be read.
    pub(super) fn rules() -> Result<Vec<String>, String> {
        let key = windows_registry::LOCAL_MACHINE
            .open(firewall_rules::WHERE)
            .map_err(|why| why.to_string())?;
        let mut lines = Vec::new();
        for (_, value) in key.values().map_err(|why| why.to_string())? {
            if let Ok(line) = String::try_from(value) {
                lines.push(line);
            }
        }
        Ok(lines)
    }

    /// Asks for the firewall to be opened: the program that sets a PC up, at the club's root,
    /// is taken onto this computer and run once with the administrator's rights
    /// ([`elevated`]). Taken, because the administrator's rights may not reach the club's
    /// share, where a student's account does. The programs the firewall was told to stop and
    /// the servers' ports go along, in the program's own words
    /// ([`firewall_rules::UNBLOCK`]). Said, when it could not be asked or was not answered
    /// yes.
    fn ask_administrator(programs: &[PathBuf], ports: (u16, u16)) -> Result<(), String> {
        let why = |why: std::io::Error| {
            trf(
                "The request could not be made ({error}).",
                &[("error", &why.to_string())],
            )
        };
        let at_root = crate::club::root().join(crate::update::BOOTSTRAP);
        let mine = std::fs::read(&at_root).map_err(why)?;
        // A program from before this asking, given a word it does not know, would start the
        // launcher again, this time with the administrator's rights.
        if !mine
            .windows(firewall_rules::UNBLOCK.len())
            .any(|at| at == firewall_rules::UNBLOCK.as_bytes())
        {
            return Err(tr(
                "The program that sets a PC up came before this launcher: open \
                 HorizonClubSetup.exe once more in the club's folder.",
            )
            .to_owned());
        }
        let taken = crate::backend::data_dir()
            .join(TAKEN)
            .join(crate::update::BOOTSTRAP);
        if let Some(folder) = taken.parent() {
            std::fs::create_dir_all(folder).map_err(why)?;
        }
        std::fs::write(&taken, mine).map_err(why)?;
        let unblocking: String = programs
            .iter()
            .map(|program| format!(" {} \"{}\"", firewall_rules::UNBLOCK, program.display()))
            .collect();
        let arguments = format!(
            "{}{unblocking} {} {}-{}",
            firewall_rules::SET_UP,
            firewall_rules::PORTS,
            ports.0,
            ports.1
        );
        let ended = elevated(&taken, &arguments);
        let _ = std::fs::remove_file(&taken);
        ended.map(drop).map_err(refused)
    }

    /// What is said when the administrator's rights were not got: Windows' reason, in its own
    /// words for all but a confirmation that was not a yes.
    fn refused(reason: u32) -> String {
        if reason == windows_sys::Win32::Foundation::ERROR_CANCELLED {
            tr("The request was refused or got no answer.").to_owned()
        } else {
            trf(
                "The request could not be made ({error}).",
                &[(
                    "error",
                    &std::io::Error::from_raw_os_error(reason as i32).to_string(),
                )],
            )
        }
    }

    /// Runs `program` with `arguments`, once, with the administrator's rights: Windows asks
    /// whoever is at the keyboard to confirm (an administrator's yes, a student's administrator's
    /// password), and this waits meanwhile. The code the program ended with; when it could not
    /// start, Windows' reason.
    pub(super) fn elevated(program: &Path, arguments: &str) -> Result<i32, u32> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
        use windows_sys::Win32::System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
        };
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, WaitForSingleObject, INFINITE,
        };
        use windows_sys::Win32::UI::Shell::{
            ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
            SHELLEXECUTEINFOW,
        };

        let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (verb, parameters) = (wide("runas"), wide(arguments));
        let file: Vec<u16> = program.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: a table of pointers and handles, none of which is read before it is set.
        let mut information: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        information.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        information.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        information.lpVerb = verb.as_ptr();
        information.lpFile = file.as_ptr();
        information.lpParameters = parameters.as_ptr();
        information.nShow = 1;
        // SAFETY: `information` is as long as it says, its strings end with a null character and
        // outlive the calls, and the handle `ShellExecuteExW` gives is closed after the wait.
        unsafe {
            // The shell's parts the call may rely on are set up on this thread first.
            let set_up = CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            ) >= 0;
            if ShellExecuteExW(&mut information) == 0 {
                let reason = GetLastError();
                if set_up {
                    CoUninitialize();
                }
                return Err(reason);
            }
            WaitForSingleObject(information.hProcess, INFINITE);
            let mut code = 0u32;
            GetExitCodeProcess(information.hProcess, &mut code);
            CloseHandle(information.hProcess);
            if set_up {
                CoUninitialize();
            }
            Ok(code as i32)
        }
    }

    /// Whether this launcher keeps its hosted servers on this computer alone, as a try does
    /// (`HORIZON_TEST_LOOPBACK`): the firewall is then in nobody's way.
    fn trying() -> bool {
        std::env::var_os("HORIZON_TEST_LOOPBACK").is_some_and(|set| set == "1")
    }

    /// Whether this launcher may ask for a PC to be set up: never while a club is tried with
    /// `HORIZON_BOOTSTRAP_NO_PC_SETUP`, the word its root program is given too.
    fn asking() -> bool {
        std::env::var_os("HORIZON_BOOTSTRAP_NO_PC_SETUP").is_none_or(|set| set.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The club's rule, as the program that sets a PC up makes it.
    const CLUB: &str = "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|Profile=Domain|\
        Profile=Private|Profile=Public|LPort=25565-25575|RA4=LocalSubnet|RA6=LocalSubnet|\
        Name=Horizon Club - hosted servers|";
    /// What Windows writes when a student cancels its question for the supervisor of a build.
    const CANCELLED: &str = "v2.33|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Private|\
        Profile=Public|App=\\\\serveur\\tice\\minecraft\\core\\club-13-1472d80\\horizon-server.exe|\
        Name=horizon-server.exe|Desc=horizon-server.exe|Defer=User|";

    /// The desktop of every account holds the club's program when its copy carries the address
    /// the root program carries. When it holds none, or another club's, that is said; and when
    /// the root program itself carries no address, the installer is what is asked for, not an
    /// administrator. What is still missing is said for each of the two, and for both.
    #[test]
    fn the_program_on_the_desktop_is_the_club_s_when_it_carries_what_the_root_program_carries() {
        let root = tempfile::tempdir().unwrap();
        let blank = || {
            let mut bytes = b"MZ the program, with the place in it. ".to_vec();
            bytes.extend_from_slice(&crate::address::MARK);
            let mut slot = [0xFF; crate::address::LENGTH];
            slot[..crate::address::MARK.len()].copy_from_slice(&crate::address::MARK);
            bytes.extend_from_slice(&slot);
            bytes
        };
        let addressed = |path: &Path, folder: &str| {
            std::fs::write(path, blank()).unwrap();
            crate::address::write_into(path, Path::new(folder)).unwrap();
            std::fs::read(path).unwrap()
        };
        let (mine, copy) = (
            root.path().join("HorizonClub.exe"),
            root.path().join("desktop.exe"),
        );
        let there = addressed(&mine, r"\\serveur\Horizon");
        // No copy there yet.
        let said = desktop_holds(&there, None, &mine, &copy).unwrap_err();
        assert!(said.contains("not on the desktop"), "{said}");
        // The same address, whatever the case it is spelled in.
        let same = addressed(&copy, r"\\SERVEUR\Horizon");
        assert_eq!(desktop_holds(&there, Some(&same), &mine, &copy), Ok(()));
        // Another club's program.
        let other = addressed(&copy, r"\\autre\Club");
        let said = desktop_holds(&there, Some(&other), &mine, &copy).unwrap_err();
        assert!(said.contains("another club"), "{said}");
        // The root program carries no address: no copy of it would open anything.
        let said = desktop_holds(&blank(), Some(&there), &mine, &copy).unwrap_err();
        assert!(said.contains("HorizonClubSetup.exe"), "{said}");

        assert_eq!(still_missing(true, Ok(())), None);
        assert!(still_missing(false, Ok(())).unwrap().contains("firewall"));
        assert!(still_missing(true, Err("the desktop".into()))
            .unwrap()
            .contains("the desktop"));
        let both = still_missing(false, Err("the desktop".into())).unwrap();
        assert!(
            both.contains("firewall") && both.contains("the desktop"),
            "{both}"
        );
    }

    /// A server is shut while a rule stops one of its programs, however Windows spelled its
    /// path; the build's other programs are the club's too, and another build's are not.
    #[test]
    fn a_rule_that_stops_a_server_s_program_shuts_it_however_windows_spelled_its_path() {
        let build = PathBuf::from(r"\\Serveur\Tice\Minecraft\core\club-13-1472d80");
        let programs = [
            build.join("horizon-server.exe"),
            build.join("horizon-client.exe"),
        ];
        let ports = (25565, 25575);
        let allowed = CANCELLED
            .replace("Action=Block", "Action=Allow")
            .replace("horizon-server.exe", "horizon-client.exe");
        let other_build = CANCELLED.replace("club-13-1472d80", "club-12-f11946d");
        assert!(judged(&[CLUB.to_owned()], &programs, ports));
        // The engine allowed access on the private and the public networks leaves the domain
        // ones shut; on every kind of network, it lets the server in.
        let everywhere = allowed.replace("|Defer=User|", "|Profile=Domain|Defer=User|");
        assert!(!judged(&[allowed], &programs, ports));
        assert!(judged(&[everywhere], &programs, ports));
        assert!(!judged(
            &[CLUB.to_owned(), CANCELLED.to_owned()],
            &programs,
            ports
        ));
        assert!(judged(&[CLUB.to_owned(), other_build], &programs, ports));
        // Reached by a mapped drive, with capitals in its path as Windows keeps them (Node.js'
        // rule on a PC of Windows 11 begins with « C:\program files\nodejs\ »).
        let by_letter = CANCELLED.replace(r"\\serveur\tice\minecraft", r"W:\tice\Minecraft");
        let server = [PathBuf::from(
            r"W:\TICE\Minecraft\core\club-13-1472d80\horizon-server.exe",
        )];
        assert!(!judged(&[CLUB.to_owned(), by_letter], &server, ports));
        // The club's other ports are not these.
        assert!(!judged(&[CLUB.to_owned()], &programs, (30001, 30005)));
    }

    /// A program is matched to a rule whatever the case of its path: the launcher's spelling is
    /// read in small letters, accents included.
    #[test]
    fn a_program_is_known_to_a_rule_whatever_the_case_of_its_path() {
        let names = spellings(Path::new(r"C:\Users\Élève\Horizon\HorizonClub.exe"));
        assert_eq!(names, ["c:\\users\\élève\\horizon\\horizonclub.exe"]);
    }

    /// For real, on a machine that gives the administrator's rights without asking (a runner's:
    /// the try's workflow names, in `HORIZON_FIREWALL_SETUP`, the program that sets a PC up, built
    /// without a window to talk in). Run once with those rights, as the launcher runs it, that
    /// program makes rules by which a server is reached, as Windows keeps them; rules that stop
    /// it, as a student's Cancel makes Windows write them, shut it; and asked again, the program
    /// takes them away. It changes that machine's firewall.
    #[cfg(windows)]
    #[test]
    #[ignore = "changes this machine's firewall: for one that is thrown away after"]
    fn a_server_windows_was_told_to_stop_is_let_in_again_by_the_program_that_sets_a_pc_up() {
        use crate::firewall_rules;
        let built = std::env::var_os("HORIZON_FIREWALL_SETUP").unwrap_or_default();
        assert!(!built.is_empty(), "HORIZON_FIREWALL_SETUP names no program");
        // A club's root program as the installer leaves it: carrying its folder's address, which
        // the copy it puts on the desktop needs (one without it is refused, and sets nothing up).
        let club = tempfile::tempdir().unwrap();
        let at_root = club.path().join(crate::update::BOOTSTRAP);
        std::fs::copy(&built, &at_root).unwrap();
        crate::address::write_into(&at_root, club.path()).unwrap();
        let setter: PathBuf = at_root;
        // A program that is on every machine, copied nowhere: on a runner, netsh, with the
        // rights, said of a copy under its TEMP (empty, then with a program's bytes) that « the
        // application name could not be resolved ».
        let program = Path::new(&std::env::var_os("SystemRoot").unwrap_or_default())
            .join("System32")
            .join("whoami.exe");
        assert!(program.is_file(), "{} is not there", program.display());
        let program = program.to_str().unwrap();
        let ports = (25565, 25575);
        let netsh = |words: &[&str]| {
            let said = std::process::Command::new("netsh")
                .args(words)
                .output()
                .unwrap();
            (
                said.status.success(),
                String::from_utf8_lossy(&said.stdout).trim().to_owned(),
            )
        };
        // The rules this try may have left on the machine.
        let club_rules = [
            "Horizon Club - hosted servers",
            "Horizon Club - LAN discovery",
            "horizon-server.exe",
            "Horizon Club try - stopped",
        ];
        let clear = || {
            for name in club_rules {
                let rule = format!("name={name}");
                let _ = netsh(&["advfirewall", "firewall", "delete", "rule", &rule]);
            }
        };
        // What this try makes, as Windows keeps it: the club's rules and those naming the
        // program. The machine's own rules are left out: a runner's already let these ports in
        // for every program, and they are not the club's.
        let ours = || {
            let sought = program.to_lowercase();
            super::windows::rules()
                .unwrap()
                .into_iter()
                .filter(|line| {
                    line.contains("Name=Horizon Club - ") || line.to_lowercase().contains(&sought)
                })
                .collect::<Vec<String>>()
        };
        let open = |lines: &[String]| judged(lines, &[PathBuf::from(program)], ports);
        let naming = |lines: &[String]| {
            let sought = program.to_lowercase();
            lines
                .iter()
                .any(|line| line.to_lowercase().contains(&sought))
        };
        // Windows writes a rule into the registry a moment after it takes it: what is waited
        // for, never for long.
        let settle = |held: &dyn Fn(&[String]) -> bool| -> Vec<String> {
            let mut lines = ours();
            for _ in 0..200 {
                if held(&lines) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                lines = ours();
            }
            lines
        };
        // The program is run as the launcher runs it: once, with the administrator's rights. Its
        // words are lost with its window: what went wrong is in its log.
        let log = || {
            std::env::var_os("LOCALAPPDATA")
                .map(|local| {
                    PathBuf::from(local)
                        .join("HorizonClub")
                        .join("bootstrap.log")
                })
                .and_then(|path| std::fs::read_to_string(path).ok())
                .unwrap_or_default()
        };
        let set_up = || {
            let arguments = format!(
                "{} {} \"{}\" {} {}-{}",
                firewall_rules::SET_UP,
                firewall_rules::UNBLOCK,
                program,
                firewall_rules::PORTS,
                ports.0,
                ports.1
            );
            let ended = super::windows::elevated(&setter, &arguments);
            assert_eq!(
                ended,
                Ok(0),
                "the program that sets a PC up ended badly. Its log:\n{}",
                log()
            );
        };

        clear();
        let lines = settle(&|lines| lines.is_empty());
        assert!(
            lines.is_empty(),
            "left on the machine:\n{}",
            lines.join("\n")
        );
        // The program sets the machine up: the club's rules are there, and by them alone the
        // servers are reached.
        set_up();
        let lines = settle(&open);
        println!(
            "the club's rules as Windows keeps them:\n{}",
            lines.join("\n")
        );
        assert!(
            open(&lines),
            "the club's rules let nobody in. Read:\n{}\nrules read in all: {}",
            lines.join("\n"),
            super::windows::rules()
                .map(|rules| rules.len())
                .unwrap_or(0)
        );
        // Windows is told to stop the program, as a student's Cancel tells it: under a plain
        // name, and under one with spaces in it, as the ones Windows writes have (Node.js' is
        // "Node.js JavaScript Runtime"). Where netsh refuses a program's name, the rule is made
        // by PowerShell's own cmdlets: Windows keeps it the same way.
        let stop = |name: &str, networks: &str| {
            let (done, said) = netsh(&[
                "advfirewall",
                "firewall",
                "add",
                "rule",
                &format!("name={name}"),
                "dir=in",
                "action=block",
                &format!("profile={networks}"),
                &format!("program={program}"),
            ]);
            if done {
                return Ok(());
            }
            let asked = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &format!(
                        "$ErrorActionPreference = 'Stop'; try {{ \
                         New-NetFirewallRule -Name '{name}' -DisplayName '{name}' \
                         -Direction Inbound -Action Block -Profile {networks} \
                         -Program '{program}' | Out-Null }} \
                         catch {{ $_.Exception.Message; exit 1 }}"
                    ),
                ])
                .output()
                .unwrap();
            let word = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
            let else_said = [word(&asked.stdout), word(&asked.stderr)].join(" ");
            if asked.status.success() {
                println!("netsh said: {said}\nthe rule was made by PowerShell's own cmdlets");
                Ok(())
            } else {
                Err(format!("netsh said: {said}\nPowerShell said: {else_said}"))
            }
        };
        for (name, networks) in [
            ("horizon-server.exe", "private,public"),
            ("Horizon Club try - stopped", "domain"),
        ] {
            stop(name, networks).unwrap();
            let lines = settle(&|lines| !open(lines));
            assert!(
                !open(&lines),
                "a rule that stops wins over the rules that let in:\n{}",
                lines.join("\n")
            );
        }
        // Asked again: no rule names the program, and the ports are let in still.
        set_up();
        let lines = settle(&|lines| !naming(lines) && open(lines));
        assert!(
            !naming(&lines),
            "a rule still names the program:\n{}\nthe set-up program's log:\n{}",
            lines.join("\n"),
            log()
        );
        assert!(open(&lines), "still shut, by:\n{}", lines.join("\n"));
        clear();
        let lines = settle(&|lines| lines.is_empty());
        assert!(
            lines.is_empty(),
            "left on the machine:\n{}",
            lines.join("\n")
        );
    }

    /// For real too, on the same machine: a program is run once with the administrator's rights
    /// and what it ended with comes back (a machine that asks nobody, as a runner's), and one
    /// that is nowhere is not run.
    #[cfg(windows)]
    #[test]
    #[ignore = "asks for the administrator's rights: for a machine that is thrown away after"]
    fn a_program_is_run_once_with_the_administrator_s_rights_and_what_it_ended_with_comes_back() {
        let windows = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        assert_eq!(
            super::windows::elevated(&windows.join("System32").join("whoami.exe"), "/groups"),
            Ok(0)
        );
        assert_eq!(
            super::windows::elevated(&windows.join("nowhere.exe"), ""),
            Err(2)
        );
    }
}
