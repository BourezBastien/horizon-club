//! One rule of Windows' firewall, as Windows keeps its rules in the registry: a line of
//! `key=value` fields between bars ([`Rule::parse`]). Every account may read them, so a
//! student's launcher tells whether the other students can enter the servers this PC hosts
//! ([`open`]) without the administrator's rights, and the program that sets a PC up knows which
//! rules to take away: those that stop the club's programs ([`stopping`]). The launcher and that
//! program (`launcher/bootstrap/src/main.rs`) compile this file both, and its tests run on any
//! system.

/// Where Windows keeps the rules of its firewall, under the computer's own data.
pub const WHERE: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";

/// What the launcher says to the program that sets a PC up: [`SET_UP`], then, for each program
/// Windows was told to stop, [`UNBLOCK`] and its path, then [`PORTS`] and the hosted servers'
/// ports (`25565-25575`), then [`CLUB`] and the club's folder.
pub const SET_UP: &str = "--set-up-pc";
pub const UNBLOCK: &str = "--unblock";
pub const PORTS: &str = "--ports";
/// The club's folder, as every PC of the room reaches it by: the programs of every build in it
/// are unblocked too. A program from before 0.7.1 does not read it, and found that folder by the
/// address written in its own file then.
pub const CLUB: &str = "--club";

/// The kinds of network a rule is on, as bits in [`Rule::profiles`].
pub const DOMAIN: u8 = 1;
pub const PRIVATE: u8 = 2;
pub const PUBLIC: u8 = 4;
/// Every kind of network a PC of the club may be on: a school's is often a domain's.
pub const NETWORKS: [u8; 3] = [DOMAIN, PRIVATE, PUBLIC];
/// `Protocol=` of the hosted servers, and of a rule about every protocol.
const TCP: u16 = 6;
const EVERY_PROTOCOL: u16 = 256;

/// A rule of Windows' firewall, as one line of the registry names it.
#[derive(Debug, PartialEq, Eq)]
pub struct Rule {
    /// `Action=Block`: the rule stops what reaches it; else it lets it in.
    pub block: bool,
    /// `Active=TRUE`: a rule that is off counts for nothing.
    pub on: bool,
    /// `Dir=In`.
    pub inbound: bool,
    /// The kinds of network the rule is on: all of them when the line names none.
    pub profiles: u8,
    /// `Protocol=`; 0 when the line names one this does not know, which is never the servers'.
    pub protocol: u16,
    /// `App=`: the one program the rule is about. None when it is about every program, and when
    /// it is about a service alone ([`Rule::service`]).
    pub program: Option<String>,
    /// `Svc=`: a rule about one service is about none of the club's programs.
    pub service: bool,
    /// The local ports the rule is about (`LPort=`, `LPort2_10=`); none when it is about every port.
    pub ports: Option<Vec<(u16, u16)>>,
    /// `Name=`, by which `netsh` finds a rule.
    pub name: String,
    /// The line holds a field this reading cannot vouch for (a Store app's `PFN`, an interface, an
    /// address, a system's version, a remote port, a word Windows keeps for its own), or lets
    /// traffic in from elsewhere than the local network: nothing says the rule lets everybody in.
    pub conditional: bool,
}

impl Rule {
    /// The rule a line of the registry names, with the line's version (`v2.33`) before the
    /// fields; none for a line that holds no field.
    pub fn parse(line: &str) -> Option<Rule> {
        let mut rule = Rule {
            block: false,
            on: false,
            inbound: false,
            profiles: 0,
            protocol: EVERY_PROTOCOL,
            program: None,
            service: false,
            ports: None,
            name: String::new(),
            conditional: false,
        };
        let mut fields = 0;
        for field in line.trim_end_matches(['\0', '|']).split('|') {
            let Some((key, value)) = field.split_once('=') else {
                continue;
            };
            fields += 1;
            match key {
                "Action" => rule.block = value == "Block",
                "Active" => rule.on = value.eq_ignore_ascii_case("true"),
                "Dir" => rule.inbound = value == "In",
                "Profile" => {
                    rule.profiles |= match value {
                        "Domain" => DOMAIN,
                        "Private" => PRIVATE,
                        "Public" => PUBLIC,
                        "Any" => DOMAIN | PRIVATE | PUBLIC,
                        _ => 0,
                    }
                }
                "Protocol" => rule.protocol = value.parse().unwrap_or(0),
                "App" => rule.program = (!value.is_empty()).then(|| value.to_owned()),
                "Svc" => rule.service = value != "Any",
                // Single ports and lists come under `LPort`, ranges under `LPort2_10`, as
                // Windows 11 and Server write them (one rule can hold both), each as many times.
                key if key == "LPort" || key.starts_with("LPort2_") => {
                    rule.ports.get_or_insert_with(Vec::new).extend(ports(value))
                }
                "Name" => rule.name = value.to_owned(),
                // Where the traffic comes from: the local network only, as the club's rules say.
                "RA4" | "RA6" | "RA42" | "RA62" => {
                    rule.conditional |= !value.eq_ignore_ascii_case("LocalSubnet");
                }
                // Words about the rule, and where Windows checks it (`Defer`), and traffic
                // through a translator's edge (`Edge`): none of them narrows it.
                "Desc" | "EmbedCtxt" | "Defer" | "Edge" => (),
                // A rule taken as letting everybody in must hold nothing but what is read here:
                // Windows' rules for its own apps name the app by its package and no program, and
                // read as being about every program they made every server look reachable.
                _ => rule.conditional = true,
            }
        }
        if rule.profiles == 0 {
            rule.profiles = DOMAIN | PRIVATE | PUBLIC;
        }
        (fields > 0).then_some(rule)
    }

    /// Whether the rule is about every program: the ports alone, as the club's rules are. It may
    /// still be conditional ([`Rule::conditional`]).
    pub fn every_program(&self) -> bool {
        self.program.is_none() && !self.service
    }

    /// Whether the rule surely lets the servers' `port` in on one of the `networks`
    /// ([`Rule::profiles`] as bits): so not a [`conditional`](`Rule::conditional`) one. A rule
    /// wrongly taken for letting nobody in costs one question more; one wrongly taken for letting
    /// everybody in leaves the servers shut with nobody asked.
    pub fn lets_in(&self, networks: u8, port: u16) -> bool {
        !self.block && !self.conditional && self.lies_on(networks, port)
    }

    /// Whether the rule stops the servers' `port` on one of the `networks`. A rule that stops
    /// wins over one that lets in.
    pub fn stops(&self, networks: u8, port: u16) -> bool {
        self.block && self.lies_on(networks, port)
    }

    /// Whether the rule is on one of the `networks` and about that TCP port: on, inbound, about
    /// TCP or every protocol, and about every port or this one.
    fn lies_on(&self, networks: u8, port: u16) -> bool {
        self.on
            && self.inbound
            && self.profiles & networks != 0
            && matches!(self.protocol, TCP | EVERY_PROTOCOL)
            && self.ports.as_ref().is_none_or(|ports| {
                ports
                    .iter()
                    .any(|(first, last)| *first <= port && port <= *last)
            })
    }
}

/// `LPort=`: `25565-25575`, `53,1900`. A word Windows knows ports by (`RPC`) names none of ours.
fn ports(text: &str) -> Vec<(u16, u16)> {
    text.split(',')
        .filter_map(|one| {
            let (first, last) = one.split_once('-').unwrap_or((one, one));
            Some((first.trim().parse().ok()?, last.trim().parse().ok()?))
        })
        .collect()
}

/// Whether the servers on the ports from `first` to `last` can be reached on every kind of
/// network ([`NETWORKS`]) by `rules` alone: each port is let in on each, and nothing stops it.
/// The rules about every program count, and those about a program `known` says is one of the
/// servers'. A rule that stops wins over one that lets in.
pub fn open<'a>(
    rules: impl IntoIterator<Item = &'a Rule>,
    known: &dyn Fn(&str) -> bool,
    first: u16,
    last: u16,
) -> bool {
    let rules: Vec<&Rule> = rules
        .into_iter()
        .filter(|rule| rule.every_program() || rule.program.as_deref().is_some_and(known))
        .collect();
    NETWORKS.into_iter().all(|networks| {
        (first..=last).all(|port| {
            rules.iter().any(|rule| rule.lets_in(networks, port))
                && !rules.iter().any(|rule| rule.stops(networks, port))
        })
    })
}

/// The rules that stop a program `known` says is one of the club's: to take them away, each by
/// the name and the program `netsh` finds a rule by, so that no other rule of the same name goes.
pub fn stopping<'a>(
    rules: impl IntoIterator<Item = &'a Rule>,
    known: &dyn Fn(&str) -> bool,
) -> Vec<(&'a str, &'a str)> {
    rules
        .into_iter()
        .filter(|rule| rule.block && rule.inbound && rule.program.as_deref().is_some_and(known))
        .map(|rule| {
            (
                rule.name.as_str(),
                rule.program.as_deref().unwrap_or_default(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Windows writes when its own question ("Allow access" or "Cancel") is answered Cancel:
    /// its lines for Node.js, on the network the PC was on then. One for TCP, one for UDP.
    const REFUSED: &str = "v2.10|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Private|\
        App=C:\\program files\\nodejs\\node.exe|Name=Node.js JavaScript Runtime|Desc=Node.js \
        JavaScript Runtime|";
    /// What it writes for Allow access: Horizon's supervisor, on a private network and a public
    /// one.
    const ALLOWED: &str = "v2.10|Action=Allow|Active=TRUE|Dir=In|Protocol=6|Profile=Private|\
        Profile=Public|App=c:\\users\\eleve\\..\\horizon-server.exe|Name=horizon-server.exe|\
        Desc=horizon-server.exe|Defer=User|";
    /// A rule Windows made for every kind of network: none is named.
    const EVERY_NETWORK: &str = "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=17|LPort=7680|\
        App=%SystemRoot%\\system32\\svchost.exe|Svc=dosvc|Name=@%systemroot%\\system32\\dosvc.dll,\
        -103|";
    const SUPERVISOR: &str = "c:\\users\\eleve\\..\\horizon-server.exe";

    /// The club's own rule, as the program that sets a PC up makes it: the hosted servers' ports.
    fn club(profiles: &str) -> String {
        format!(
            "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|{profiles}\
             LPort=25565-25575|RA4=LocalSubnet|RA6=LocalSubnet|Name=Horizon Club - hosted servers|"
        )
    }

    /// A Cancel for the supervisor of `who`'s, on a private network and a public one.
    fn refused(who: &str) -> String {
        ALLOWED
            .replace("Action=Allow", "Action=Block")
            .replace("eleve", who)
    }

    fn line(text: &str) -> Rule {
        Rule::parse(text).unwrap()
    }

    /// Whether the hosted servers are reachable by `rules`, with `SUPERVISOR` the club's program.
    fn reachable(rules: &[Rule]) -> bool {
        let known = |program: &str| program == SUPERVISOR;
        open(rules, &known, 25565, 25575)
    }

    /// The fields are where Windows puts them, and a network named twice is read twice.
    #[test]
    fn a_rule_is_read_as_windows_wrote_it() {
        assert_eq!(
            line(REFUSED),
            Rule {
                block: true,
                on: true,
                inbound: true,
                profiles: PRIVATE,
                protocol: 6,
                program: Some("C:\\program files\\nodejs\\node.exe".to_owned()),
                service: false,
                ports: None,
                name: "Node.js JavaScript Runtime".to_owned(),
                conditional: false,
            }
        );
        let allowed = line(ALLOWED);
        assert!(!allowed.block);
        assert!(!allowed.conditional);
        assert_eq!(allowed.profiles, PRIVATE | PUBLIC);
        assert_eq!(allowed.program.as_deref(), Some(SUPERVISOR));
        // No network named: every one. A line that holds no field names no rule.
        assert_eq!(line(EVERY_NETWORK).profiles, DOMAIN | PRIVATE | PUBLIC);
        assert_eq!(Rule::parse("v2.33|"), None);
        assert_eq!(Rule::parse(""), None);
    }

    /// The ports are read as a range and as a list, and a word in their place is no port.
    #[test]
    fn the_ports_of_a_rule_are_a_range_or_a_list() {
        assert_eq!(line(&club("")).ports, Some(vec![(25565, 25575)]));
        let listed =
            line("v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=53,1900-1901|Name=x|");
        assert_eq!(listed.ports, Some(vec![(53, 53), (1900, 1901)]));
        assert_eq!(line(EVERY_NETWORK).ports, Some(vec![(7680, 7680)]));
        let words = line("v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=RPC|Name=x|");
        assert_eq!(words.ports, Some(vec![]));
    }

    /// Windows 11 and Server 2025 keep a rule for a range of ports under another name,
    /// `LPort2_10`: the club's own rule, as a server's Windows kept it once the program that sets
    /// a PC up ran, was read as being about no port, so about every one. Lines as they were read.
    #[test]
    fn a_range_of_ports_is_read_under_both_of_its_names() {
        let club = "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort2_10=25565-25575|\
                    RA4=LocalSubnet|RA6=LocalSubnet|Name=Horizon Club - hosted servers|";
        assert_eq!(line(club).ports, Some(vec![(25565, 25575)]));
        // By the club's rule alone the servers are reached.
        assert!(reachable(&[line(club)]));
        // One rule can hold a single port and a range.
        let both = "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=554|\
                    LPort2_10=8554-8558|RA4=LocalSubnet|RA6=LocalSubnet|\
                    App=%SystemRoot%\\system32\\svchost.exe|Svc=FrameServer|Name=x|";
        assert_eq!(line(both).ports, Some(vec![(554, 554), (8554, 8558)]));
        // Another range, about every program, lets nothing of the servers' in.
        let other = "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort2_10=5000-5020|Name=x|";
        assert_eq!(line(other).ports, Some(vec![(5000, 5020)]));
        assert!(!reachable(&[line(other)]));
        // A word in the place of ports names none of ours.
        assert_eq!(
            line(&other.replace("5000-5020", "IPTLSIn")).ports,
            Some(vec![])
        );
    }

    /// Windows' rules for its own apps name the app by its package, not by a program, and hold no
    /// port: read as being about every program and every port, they made every server look
    /// reachable on a PC of Windows 11. The line is as it was read there.
    #[test]
    fn a_rule_windows_made_for_one_of_its_apps_lets_nobody_else_in() {
        let store = "v2.33|Action=Allow|Active=TRUE|Dir=In|Profile=Domain|Profile=Private|\
                     Profile=Public|Name=Microsoft Store|Desc=Microsoft Store|\
                     PFN=Microsoft.WindowsStore_8wekyb8bbwe|\
                     LUOwn=S-1-5-21-3137980849-3095858480-2265963467-1001|\
                     EmbedCtxt=Microsoft Store|Platform=2:6:2|Platform2=GTEQ|";
        let rule = line(store);
        assert!(rule.every_program());
        assert!(rule.conditional);
        assert!(!reachable(&[rule]));
        // The club's rule lets the local network in. From anywhere else, nothing is sure.
        let club = club("");
        assert!(reachable(&[line(&club)]));
        assert!(!reachable(&[line(
            &club.replace("LocalSubnet", "Internet")
        )]));
    }

    /// A server is reachable when every kind of network lets each of its ports in and nothing
    /// stops them. A student's Cancel keeps it out even where the club's rule lets the port in,
    /// and so does a port let in on one kind of network alone.
    #[test]
    fn the_servers_are_reachable_when_every_network_lets_them_in_and_nothing_stops_them() {
        // The club's rule, as Windows spells it either way.
        assert!(reachable(&[line(&club(
            "Profile=Domain|Profile=Private|Profile=Public|"
        ))]));
        assert!(reachable(&[line(&club(""))]));
        // An Allow access lets the private and the public networks in, and leaves the domain
        // ones shut: a school's network is often one.
        assert!(!reachable(&[line(ALLOWED)]));
        let everywhere = ALLOWED.replace("|Profile=Public", "|Profile=Public|Profile=Domain");
        assert!(reachable(&[line(&everywhere)]));
        // Nothing lets the port in.
        assert!(!reachable(&[]));
        // Cancelled: the rule that stops wins, on every network it is on.
        assert!(!reachable(&[line(&club("")), line(&refused("eleve"))]));
        let domain = refused("eleve").replace("Profile=Private|Profile=Public", "Profile=Domain");
        assert!(!reachable(&[line(&club("")), line(&domain)]));
        // A rule that is off stops nothing.
        let off = refused("eleve").replace("Active=TRUE", "Active=FALSE");
        assert!(reachable(&[line(&club("")), line(&off)]));
        // Let in on the private networks alone: the public and the domain ones stay shut.
        assert!(!reachable(&[line(&ALLOWED.replace("|Profile=Public", ""))]));
        // Another program's rule lets nothing of the club's in, nor does a service's.
        assert!(!reachable(&[line(
            &ALLOWED.replace("horizon-server.exe", "javaw.exe")
        )]));
        let service = line(
            "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=25565-25575|Svc=dosvc|Name=x|",
        );
        assert!(!reachable(&[service]));
        // Part of the range alone.
        let part =
            line("v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=25565-25570|Name=x|");
        assert!(!reachable(&[part]));
    }

    /// The rules to take away are those that stop a program of the club's, by the name and the
    /// program `netsh` finds them by: not those about another program, not those that let in.
    #[test]
    fn the_rules_that_stop_the_club_s_programs_are_named_for_netsh() {
        let known = |program: &str| program == SUPERVISOR;
        let rules = [
            line(&refused("eleve")),
            line(&ALLOWED.replace("horizon-server.exe", "javaw.exe")),
            line(ALLOWED),
            line(&refused("bastien")),
        ];
        assert_eq!(
            stopping(&rules, &known),
            [("horizon-server.exe", SUPERVISOR)]
        );
    }
}
