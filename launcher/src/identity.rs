//! Who plays: the Windows session's login, folded to a Minecraft name. The school edition has no
//! accounts; the name is the only thing that tells one student's game from another's.
//!
//! The college's sessions are written `family.first` (`dupont.marie`). Since 0.6.3 such a session
//! plays under its first name alone (`Marie`): a name shows no family name, in the game as on the
//! share. When two students of a club have the same first name, the one whose launcher claimed it
//! first keeps it, and the other adds the first letter of the family name, then a second one
//! (`Marie`, `Marie_D`, `Marie_Du`): the letter is all anyone sees of the family. A session with
//! no dot in it plays under its folded login, as before.
//!
//! The names taken are claimed in the club's `online\names\`, one file each, which says the name
//! the student had before (`Dmarie`): what players had under those names (their inventory in a
//! world, their place on a server) is carried to today's names by [`carry`], as that folder
//! tells which is which.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

/// Why a Windows session cannot play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityError {
    /// The login folds to fewer than three characters, too short for a Minecraft name.
    TooShort,
    /// The session is one several students share (`shared_accounts` of the club's `club.toml`):
    /// they would all play under the one name.
    Shared,
}

impl IdentityError {
    /// What the window says of it.
    pub fn message(self) -> String {
        crate::i18n::tr(match self {
            IdentityError::TooShort => {
                "This Windows session's name cannot make a player name, so the game can't start."
            }
            IdentityError::Shared => {
                "This Windows session is shared by several students, so the game can't start. Ask \
                 the club's supervisor for a session of your own."
            }
        })
        .to_string()
    }
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IdentityError::TooShort => write!(f, "the login folds to fewer than three characters"),
            IdentityError::Shared => write!(f, "the login is one several students share"),
        }
    }
}

/// The Windows session's login: `USERNAME` (else `USER`), keeping only the part after the last
/// `\`, as `USERDOMAIN\USERNAME` spells it.
pub fn login() -> Option<String> {
    let who = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()?;
    let who = after_last_backslash(&who).to_owned();
    (!who.is_empty()).then_some(who)
}

/// Whether the Windows session `login` is one of the `shared` ones, whatever the case either is
/// written in (`eleve` is `Élève`).
pub fn is_shared(login: &str, shared: &[String]) -> bool {
    let login = login.trim().to_lowercase();
    shared
        .iter()
        .any(|account| account.trim().to_lowercase() == login)
}

/// The part of `who` after the last `\`, or all of it when there is none.
fn after_last_backslash(who: &str) -> &str {
    who.rsplit('\\').next().unwrap_or_default()
}

/// One lower-cased character folded the way a Minecraft name is written: itself when it is a
/// letter, a digit or `_`; a Latin-1 letter with its accent dropped; anything else dropped.
fn fold_char(c: char) -> Option<char> {
    match c {
        'a'..='z' | '0'..='9' | '_' => Some(c),
        // The letters of Latin-1 that carry only an accent (à-å, ç, è-ë, ì-ï, ñ, ò-ö, ù-ü, ý, ÿ):
        // the letter without it. Other letters (æ, ø, þ, ß) and everything beyond Latin-1 are
        // dropped, as any character that is not a letter, a digit or `_` is.
        '\u{e0}'..='\u{e5}' => Some('a'),
        '\u{e7}' => Some('c'),
        '\u{e8}'..='\u{eb}' => Some('e'),
        '\u{ec}'..='\u{ef}' => Some('i'),
        '\u{f1}' => Some('n'),
        '\u{f2}'..='\u{f6}' => Some('o'),
        '\u{f9}'..='\u{fc}' => Some('u'),
        '\u{fd}' | '\u{ff}' => Some('y'),
        _ => None,
    }
}

/// The login folded to what a Minecraft name is made of: accents dropped, lower-cased, and only
/// letters, digits and `_` kept (`j.dupont` and `Jérôme.Dùpont` both fold to `jeromedupont`).
fn fold(login: &str) -> String {
    login
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(fold_char)
        .collect()
}

/// FNV-1a, 32 bits, over the folded login: a stable hash, so the same Windows login gives the
/// same name on every PC of the club.
fn fnv1a(text: &str) -> u32 {
    let mut hash = 2166136261u32;
    for byte in text.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16777619);
    }
    hash
}

/// The most a Minecraft name is long.
const LONGEST: usize = 16;

/// A name longer than the game takes: its first twelve letters, `_`, and three hexadecimal
/// characters of a stable hash of it.
fn shortened(name: &str) -> String {
    let stem: String = name.chars().take(12).collect();
    format!("{}_{:03x}", stem, fnv1a(name) & 0xfff)
}

/// The name a session played under before its first name was shown alone ([`wanted`]): its
/// folded login with its first letter capitalised (`j.dupont` was `Jdupont`). It is the one such
/// a session still plays under.
pub fn former_name(login: &str) -> Result<String, IdentityError> {
    let folded = fold(login);
    if folded.chars().count() < 3 {
        return Err(IdentityError::TooShort);
    }
    if folded.chars().count() > LONGEST {
        return Ok(shortened(&folded));
    }
    let mut chars = folded.chars();
    // The first character capitalised, a digit or `_` left as it is.
    let first = chars.next().unwrap().to_uppercase().to_string();
    Ok(first + chars.as_str())
}

/// The session's family name, folded, and its first name as it is written, when it is written
/// `family.first`: the first dot of the login divides them. None when it has no dot, or when
/// one of the two gives no letter.
fn family_and_first(login: &str) -> Option<(String, &str)> {
    let (family, first) = login.split_once('.')?;
    let family = fold(family);
    (!family.is_empty() && !shown(first).is_empty()).then_some((family, first))
}

/// A first name as a Minecraft name writes it: folded, and capitalised again after a hyphen, an
/// apostrophe, a space or a dot (`marie-claire` is `MarieClaire`).
fn shown(first: &str) -> String {
    let mut name = String::new();
    let mut start = true;
    for c in first.chars().flat_map(char::to_lowercase) {
        if let Some(c) = fold_char(c) {
            let capital = if start {
                c.to_uppercase().next().unwrap_or(c)
            } else {
                c
            };
            name.push(capital);
            start = false;
        } else if matches!(c, '-' | '\'' | '\u{2019}' | ' ' | '.') {
            start = true;
        }
    }
    name
}

/// The names a session may play under, the one it wants first: its first name alone; then the
/// same with its family name's letters, one more each time (`Marie`, `Marie_D`, `Marie_Du`),
/// as long as a name has room. A first name under three letters is never alone (`Li_D`). A first
/// name too long for a name of its own is shortened ([`shortened`]) and has room for nothing
/// else. A session with no first name after a dot has the one name it always had
/// ([`former_name`]). A login that gives fewer than three characters is an error.
fn wanted(login: &str) -> Result<Vec<String>, IdentityError> {
    let Some((family, first)) = family_and_first(login) else {
        return former_name(login).map(|name| vec![name]);
    };
    let alone = shown(first);
    let room = |name: &str| name.chars().count() <= LONGEST;
    let mut names = Vec::new();
    if alone.chars().count() >= 3 && room(&alone) {
        names.push(alone.clone());
    }
    for letters in 1..=family.chars().count() {
        let said: String = family.chars().take(letters).collect();
        let with = format!("{}_{}{}", alone, said[..1].to_uppercase(), &said[1..]);
        if !room(&with) {
            break;
        }
        names.push(with);
    }
    if names.is_empty() {
        names.push(shortened(&alone));
    }
    Ok(names)
}

/// The Minecraft name of a Windows login: the first of its names ([`wanted`]) that is not
/// taken. `taken` says of a name whether another student of the club claimed it (`Some(false)`
/// when it is free, or this session's); `None` when nothing can say, and the name is free then.
/// The last name is kept when every one is taken: it is the one that spells the family most, and
/// two sessions of a club never share a family name and a first name.
pub fn player_name(
    login: &str,
    taken: &mut dyn FnMut(&str) -> Option<bool>,
) -> Result<String, IdentityError> {
    let names = wanted(login)?;
    let last = names.len() - 1;
    Ok(names
        .into_iter()
        .enumerate()
        .find(|(at, name)| *at == last || !taken(name).unwrap_or(false))
        .map(|(_, name)| name)
        .unwrap_or_default())
}

/// Who plays on this Windows session: their Minecraft name ([`player_name`]), the names of a
/// club claimed as they are tried ([`claim`]); unless `shared` lists the session's login among
/// those several students share, which play under no name at all.
pub fn player(shared: &[String]) -> Result<String, IdentityError> {
    let login = login().ok_or(IdentityError::TooShort)?;
    if is_shared(&login, shared) {
        return Err(IdentityError::Shared);
    }
    if !crate::club::has_root() {
        return player_name(&login, &mut |_| None);
    }
    let names = crate::club::online_dir().join(NAMES);
    let former = former_name(&login)?;
    player_name(&login, &mut |name| claim(&names, name, &former))
}

/// Where the names taken by the students of a club are kept, under the club's `online\`: a file
/// for each, named after today's name, saying the one before.
pub const NAMES: &str = "names";

/// Whether `name` is this session's in the club's `names` folder: it is when the file says the
/// name the session had before (`former`), or when nobody had it and the file is made now. It
/// is another student's when a file is there that says something else. `None` when nothing can
/// say: the folder cannot be made or written in, and the name is free then.
fn claim(names: &Path, name: &str, former: &str) -> Option<bool> {
    let file = names.join(name);
    match fs::read(&file) {
        Ok(there) => return Some(there == former.as_bytes()),
        Err(e) if e.kind() != ErrorKind::NotFound => return None,
        Err(_) => (),
    }
    fs::create_dir_all(names).ok()?;
    match OpenOptions::new().write(true).create_new(true).open(&file) {
        Ok(mut made) => made.write_all(former.as_bytes()).ok().map(|_| true),
        // Claimed by another in the meantime.
        Err(e) => (e.kind() == ErrorKind::AlreadyExists).then_some(false),
    }
}

/// The club's names of today with those of before, as its `names` folder says them: `Marie`
/// was `Dmarie`. Nothing when the club has none, or when a file says nothing.
pub fn phone_book() -> Vec<(String, String)> {
    let mut book = Vec::new();
    let names = crate::club::online_dir().join(NAMES);
    for entry in fs::read_dir(&names).into_iter().flatten().flatten() {
        let (Ok(name), Ok(former)) = (
            entry.file_name().into_string(),
            fs::read_to_string(entry.path()),
        ) else {
            continue;
        };
        let former = former.trim();
        if !former.is_empty() && former != name {
            book.push((former.to_owned(), name));
        }
    }
    book
}

/// The player's identifier in a world, as vanilla makes it for a name no account answers for
/// (`OfflinePlayer:<name>`): the name of the files that hold what a player has in a world, and
/// the one a server's lists know a player by.
pub fn player_id(name: &str) -> String {
    let id = horizon_platform::protocol::offline_uuid(name);
    let text = format!("{id:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..]
    )
}

/// Carries what players had under their names of before to today's in the world folder `world`,
/// as `book` pairs them: their data (inventory, place, experience), their advancements and their
/// statistics, each copied to today's file when the one of before is there and today's is not.
/// The files of before stay. How many were carried.
pub fn carry(world: &Path, book: &[(String, String)]) -> usize {
    let mut carried = 0;
    for (former, name) in book {
        let (before, today) = (player_id(former), player_id(name));
        for (folder, file) in [
            ("playerdata", format!("{today}.dat")),
            ("advancements", format!("{today}.json")),
            ("stats", format!("{today}.json")),
        ] {
            let from = world.join(folder).join(file.replace(&today, &before));
            let to = world.join(folder).join(file);
            if from.is_file() && !to.exists() && fs::copy(&from, &to).is_ok() {
                carried += 1;
            }
        }
    }
    carried
}

/// Carries the names in a list of players (the launcher's friends) from those of before to
/// today's, as `book` pairs them. A player is kept once, at the first place they are named.
pub fn carried_names(players: &[String], book: &[(String, String)]) -> Vec<String> {
    let mut today: Vec<String> = Vec::new();
    for player in players {
        let name = book
            .iter()
            .find(|(had, _)| had == player)
            .map_or(player.clone(), |(_, name)| name.clone());
        if !today.contains(&name) {
            today.push(name);
        }
    }
    today
}

/// Carries what the players of this computer had under their names of before to today's
/// ([`carry`]), where the launcher finds their files: in each world of the game's saves, in each
/// server the launcher hosts (its world and its lists), and in the student's friends
/// ([`carried_names`]). On a thread of its own: nothing waits for it, and it runs at each start
/// of the launcher, so a player whose name came later is caught then; a server carries again
/// before it runs (`servers::prepare_run`).
pub fn carry_on_this_computer() {
    std::thread::spawn(|| {
        let book = phone_book();
        if book.is_empty() {
            return;
        }
        let friends = crate::friends::load();
        let today = carried_names(&friends, &book);
        if today != friends {
            let _ = crate::friends::save(&today);
        }
        for (_, world) in crate::servers::player_worlds() {
            carry(&world, &book);
        }
        for server in crate::servers::list() {
            crate::servers::carry_names(&server.dir, &book);
            if let Some(world) = crate::servers::file_setting(&server.dir, "world", "name") {
                carry(&server.dir.join(world), &book);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_written_family_first_plays_under_its_first_name() {
        let free = |login: &str| player_name(login, &mut |_| None).unwrap();
        assert_eq!(free("dupont.marie"), "Marie");
        assert_eq!(free("DURAND.Jérôme"), "Jerome");
        assert_eq!(free("dupont.marie-claire"), "MarieClaire");
        assert_eq!(free("o'connor.anne marie"), "AnneMarie");
        assert_eq!(free("Lefèvre.CÉLINE"), "Celine");
        // A first name under three letters takes the family name's first letter at once.
        assert_eq!(free("dupont.li"), "Li_D");
        // A session with no dot, or one that gives no first name, plays as before.
        assert_eq!(free("Dupont_Jean-Luc2"), "Dupont_jeanluc2");
        assert_eq!(free("dupont."), "Dupont");
        assert_eq!(free(".marie"), "Marie");
        assert_eq!(free("eleve"), former_name("eleve").unwrap());
    }

    /// Two students of a club with the same first name are told apart by the first letter of
    /// their family name, then by one more, each keeping the name another did not take.
    #[test]
    fn two_students_with_the_same_first_name_are_told_apart_by_their_family_name() {
        // The club's claims, as its `names` folder holds them.
        let mut names: Vec<String> = Vec::new();
        let mut name = |login: &str| {
            let taken = names.clone();
            let name =
                player_name(login, &mut |name| Some(taken.iter().any(|n| n == name))).unwrap();
            names.push(name.clone());
            name
        };
        assert_eq!(name("durand.marie"), "Marie");
        assert_eq!(name("dupont.marie"), "Marie_D");
        assert_eq!(name("duval.marie"), "Marie_Du");
        assert_eq!(name("dupont.jean"), "Jean");
        assert_eq!(name("dupont.jean-luc"), "JeanLuc");
        assert_eq!(name("martin.marie"), "Marie_M");
        assert_eq!(name("dupont.li"), "Li_D");
        // A family of five Maries: the last keeps the name that spells the family most, and it
        // is kept even when it is taken too.
        let fifth = |taken: &[&str]| {
            player_name("rivoire.marie", &mut |name| Some(taken.contains(&name))).unwrap()
        };
        assert_eq!(fifth(&["Marie", "Marie_R", "Marie_Ri"]), "Marie_Riv");
        assert_eq!(
            fifth(&["Marie", "Marie_R", "Marie_Ri", "Marie_Riv", "Marie_Rivo"]),
            "Marie_Rivoi"
        );
        assert_eq!(
            fifth(&[
                "Marie",
                "Marie_R",
                "Marie_Ri",
                "Marie_Riv",
                "Marie_Rivo",
                "Marie_Rivoi"
            ]),
            "Marie_Rivoir"
        );
        // Every name taken: the last is kept all the same.
        assert_eq!(
            fifth(&[
                "Marie",
                "Marie_R",
                "Marie_Ri",
                "Marie_Riv",
                "Marie_Rivo",
                "Marie_Rivoi",
                "Marie_Rivoir",
                "Marie_Rivoire"
            ]),
            "Marie_Rivoire"
        );
        // A family name is spelled as far as a name of the game has room, and no further.
        let family = "dupontconstantinopoulos";
        let taken: Vec<String> = std::iter::once("Marie".to_owned())
            .chain(
                (1..=10).map(|n| format!("Marie_{}{}", family[..1].to_uppercase(), &family[1..n])),
            )
            .collect();
        let longest = player_name("dupontconstantinopoulos.marie", &mut |name| {
            Some(taken.iter().any(|there| there == name))
        })
        .unwrap();
        assert_eq!(longest, "Marie_Dupontcons");
        assert_eq!(longest.chars().count(), 16);
    }

    /// A first name longer than a name of the game keeps twelve letters and three of a stable
    /// hash of it, with no room for the family name.
    #[test]
    fn a_first_name_too_long_is_shortened_by_a_stable_hash() {
        let free = |login: &str| player_name(login, &mut |_| None).unwrap();
        let name = free("dupont.jean-baptiste-xavier");
        assert_eq!(name.chars().count(), 16);
        assert_eq!(&name[..12], "JeanBaptiste");
        assert_eq!(name.as_bytes()[12], b'_');
        assert_eq!(name, free("DUPONT.Jean Baptiste Xavier"));
    }

    /// A name claimed is this session's while the file says what it was called before; another
    /// session, with another name before, is told it is taken.
    #[test]
    fn a_name_claimed_belongs_to_the_session_whose_name_before_it_says() {
        let names = tempfile::tempdir().unwrap();
        assert_eq!(claim(names.path(), "Marie", "Dmarie"), Some(true));
        assert_eq!(
            fs::read_to_string(names.path().join("Marie")).unwrap(),
            "Dmarie"
        );
        assert_eq!(claim(names.path(), "Marie", "Dmarie"), Some(true));
        assert_eq!(claim(names.path(), "Marie", "Mmarie"), Some(false));
        assert_eq!(claim(names.path(), "Marie_M", "Mmarie"), Some(true));
        // A file that says nothing is nobody's, and stays.
        fs::write(names.path().join("Jean"), "").unwrap();
        assert_eq!(claim(names.path(), "Jean", "Jdupont"), Some(false));
        // Nothing can say of a folder that cannot be written in.
        let shut = names.path().join("shut");
        fs::write(&shut, "a file, not a folder").unwrap();
        assert_eq!(claim(&shut, "Marie", "Dmarie"), None);
    }

    /// A friends list names the players as they are called today: one whose name came with the
    /// first names is carried, one who kept their name stays, and nobody is in it twice.
    #[test]
    fn a_friends_list_names_its_players_as_they_are_called_today() {
        let book = [
            ("Dmarie".to_owned(), "Marie".to_owned()),
            ("Jdupont".to_owned(), "Jean".to_owned()),
        ];
        let players = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(
            carried_names(&players(&["Jdupont", "Bob", "Dmarie"]), &book),
            players(&["Jean", "Bob", "Marie"])
        );
        // A friend who is Marie today under another name of before is not kept twice.
        assert_eq!(
            carried_names(&players(&["Marie", "Dmarie"]), &book),
            players(&["Marie"])
        );
        assert_eq!(carried_names(&players(&["Bob"]), &[]), players(&["Bob"]));
    }

    /// The player's identifier is vanilla's own: the published one of a name without an account.
    #[test]
    fn the_player_s_identifier_is_vanilla_s() {
        assert_eq!(player_id("Notch"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
        assert_ne!(player_id("Dmarie"), player_id("Marie"));
    }

    /// What a player had in a world under their name of before (data, advancements, statistics)
    /// is found under today's name; what another had, or today's own newer file, is left alone.
    #[test]
    fn what_a_player_had_under_their_name_of_before_is_carried_to_today_s() {
        let root = tempfile::tempdir().unwrap();
        let world = root.path().join("world");
        let book = [("Dmarie".to_owned(), "Marie".to_owned())];
        assert_eq!(carry(&world, &book), 0, "a world that is not there");
        let (before, today) = (player_id("Dmarie"), player_id("Marie"));
        for (folder, from, text) in [
            ("playerdata", format!("{before}.dat"), "an inventory"),
            ("advancements", format!("{before}.json"), "advancements"),
        ] {
            fs::create_dir_all(world.join(folder)).unwrap();
            fs::write(world.join(folder).join(from), text).unwrap();
        }
        let other = world
            .join("playerdata")
            .join(format!("{}.dat", player_id("Ddupont")));
        fs::write(&other, "someone else's").unwrap();
        assert_eq!(carry(&world, &book), 2);
        assert_eq!(
            fs::read_to_string(world.join("playerdata").join(format!("{today}.dat"))).unwrap(),
            "an inventory"
        );
        assert!(world
            .join("advancements")
            .join(format!("{today}.json"))
            .is_file());
        // The files of before stay, and what belongs to no name of the book is left alone.
        assert!(world
            .join("playerdata")
            .join(format!("{before}.dat"))
            .is_file());
        assert_eq!(fs::read_to_string(&other).unwrap(), "someone else's");
        assert_eq!(carry(&world, &book), 0, "a second run carries nothing more");
        // Today's own file is never written over.
        let mine = world.join("playerdata").join(format!("{today}.dat"));
        fs::write(&mine, "a newer inventory").unwrap();
        carry(&world, &book);
        assert_eq!(fs::read_to_string(mine).unwrap(), "a newer inventory");
    }

    #[test]
    fn a_login_that_folds_to_two_characters_is_an_error() {
        for login in ["É4", "..", ""] {
            assert_eq!(
                player_name(login, &mut |_| None),
                Err(IdentityError::TooShort),
                "{login}"
            );
        }
        // One letter of a first name still makes a name with the family name's first.
        assert_eq!(player_name("d.é", &mut |_| None).unwrap(), "E_D");
        assert_eq!(player_name("é.4", &mut |_| None).unwrap(), "4_E");
        assert!(player_name("E4_", &mut |_| None).is_ok());
    }

    #[test]
    fn a_shared_session_is_found_whatever_its_case() {
        let shared = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let listed = shared(&["eleve", " Eleve-Test "]);
        assert!(is_shared("eleve", &listed));
        assert!(is_shared("ELEVE", &listed));
        assert!(is_shared("eleve-test", &listed));
        assert!(
            !is_shared("eleves", &listed),
            "a longer login is another session"
        );
        assert!(!is_shared("dupont", &listed));
        // Nothing listed: no session is shared.
        assert!(!is_shared("eleve", &Vec::new()));
        assert!(is_shared("Élève", &shared(&["éLèVe"])));
    }

    /// Every session that cannot play has its message, said in the launcher's language.
    #[test]
    fn a_session_that_cannot_play_says_why() {
        let said = crate::i18n::tr_in(
            crate::i18n::current(),
            "This Windows session is shared by several students, so the game can't start. Ask \
             the club's supervisor for a session of your own.",
        );
        assert_eq!(IdentityError::Shared.message(), said);
        assert!(IdentityError::TooShort.message().contains("player name"));
    }

    /// A session with no dot in its login keeps the name it always had: the folded login with
    /// its first letter capitalised, and past 16 characters the first 12, `_`, three hexadecimal
    /// characters of the folded login's hash (its low 12 bits).
    #[test]
    fn a_session_with_no_first_name_keeps_the_name_it_had() {
        assert_eq!(former_name("j.dupont").unwrap(), "Jdupont");
        assert_eq!(former_name("Jérôme.Dùpont").unwrap(), "Jeromedupont");
        // Letters, digits and `_` only; exactly 16 characters is still the folded name itself.
        assert_eq!(former_name("Dupont_Jean-Luc2").unwrap(), "Dupont_jeanluc2");
        // The part after the last `\` is the login.
        assert_eq!(after_last_backslash(r"CLUB\j.dupont"), "j.dupont");
        assert_eq!(after_last_backslash("j.dupont"), "j.dupont");
        let twenty = "abcdefghijklmnopqrst";
        let name = former_name(twenty).unwrap();
        assert_eq!(name.chars().count(), 16);
        assert_eq!(&name[..12], "abcdefghijkl");
        assert_eq!(name.as_bytes()[12], b'_');
        let digits = &name[13..];
        assert_eq!(digits.len(), 3);
        assert!(digits
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        // The same login in any case gives the same name.
        assert_eq!(former_name(&twenty.to_uppercase()).unwrap(), name);
        // Two long logins that share their first 13 characters stay apart.
        assert_ne!(
            former_name("aaaaaaaaaaaaaXXXX").unwrap(),
            former_name("aaaaaaaaaaaaaYYYY").unwrap()
        );
    }

    /// The published FNV-1a 32-bit test vectors (draft-eastlake-fnv): the hash a long name
    /// stands on is the standard one, not a private mixing.
    #[test]
    fn the_hash_is_fnv1a_32() {
        assert_eq!(fnv1a(""), 0x811c9dc5);
        assert_eq!(fnv1a("a"), 0xe40c292c);
        assert_eq!(fnv1a("foobar"), 0xbf9cf968);
    }
}
