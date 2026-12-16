//! The orders the club's administration sends to the launchers, and what each answers
//! (docs/school-edition/admin.md). They write to each other in the club's folder, as the lock
//! does: `online\orders\<computer>.hc1` holds the orders for one computer, one to a line, and
//! `online\answers\<computer>.json` what its launcher answered. No port and no rule of the
//! firewall, and no new right on the share: students write in `online\` already, so a mailbox is
//! nobody's proof. The
//! administration signs each order with the key in `admin\keys\`
//! ([`crate::admin_keys::Keys::signing`]), and a launcher checks the signature with the public
//! half every PC reads in `club-admin.json`. No order is taken twice, none for another computer,
//! and none that waited too long.
use crate::i18n::{tr, trf};
use crate::servers;
use base64::Engine as _;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The first word of an order on the wire.
pub const MARK: &str = "HC1";
/// What makes each order unlike another.
const NONCE: usize = 16;
/// How long an order may wait in its mailbox: seconds. A launcher that was off does not do,
/// an hour later, what was asked of it then.
const LATE: u64 = 120;
/// How many orders a launcher remembers having taken.
const REMEMBER: usize = 4096;
/// How many answers a launcher keeps for the administration to read.
pub const KEPT: usize = 64;
/// The folder under `online\` where the orders wait, one file for a computer.
pub const ORDERS: &str = "orders";
/// The folder under `online\` where the answers wait, one file for a computer.
pub const ANSWERS: &str = "answers";
/// How often a launcher looks in its mailbox while the administration writes to it, and while
/// it doesn't.
const OFTEN: Duration = Duration::from_secs(1);
const SELDOM: Duration = Duration::from_secs(4);
/// For how long the administration's last order makes a launcher look often.
const AWAKE: Duration = Duration::from_secs(180);

/// The 32 bytes of a signing key in the form the library reads (RFC 5958: the header, then the
/// key).
fn document(seed: &[u8; 32]) -> Vec<u8> {
    const HEAD: [u8; 16] = [
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    let mut document = HEAD.to_vec();
    document.extend_from_slice(seed);
    document
}

fn pair(seed: &[u8; 32]) -> Result<Ed25519KeyPair, String> {
    Ed25519KeyPair::from_pkcs8_maybe_unchecked(&document(seed)).map_err(|_| {
        tr("The administration's signing key says nothing that can be read.").to_string()
    })
}

/// The public half of the signing key, for `club-admin.json`.
pub fn public(seed: &[u8; 32]) -> [u8; 32] {
    pair(seed)
        .map(|pair| pair.public_key().as_ref().try_into().unwrap())
        .unwrap_or([0; 32])
}

/// The public half of the administration's signing key, as the club's file says it.
pub fn key() -> Option<[u8; 32]> {
    crate::club_state::current()
        .and_then(|state| crate::club_state::decode(&state.key))
        .and_then(|bytes| <[u8; 32]>::try_from(bytes.as_slice()).ok())
}

/// Whether `signature` was made over `message` by the key whose public half is `public`.
pub fn verified(public: &[u8; 32], message: &[u8], signature: &[u8]) -> bool {
    UnparsedPublicKey::new(&ED25519, public)
        .verify(message, signature)
        .is_ok()
}

/// What the administration asks of a launcher.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Order {
    /// The servers of this computer, and how each does.
    Servers,
    /// A command to a server's console: the game's answer.
    Console {
        server: String,
        line: String,
    },
    /// The last lines of a server's log.
    Log {
        server: String,
        lines: usize,
    },
    Stop {
        server: String,
    },
    /// Restarts a server; one that is stopped starts.
    Restart {
        server: String,
    },
    /// Makes a player an operator of the server, as its operators are (level 2): the supervisor
    /// who comes to play there.
    Operator {
        server: String,
        player: String,
    },
}

/// An order as it travels. What is signed is the computer it is for, the moment, the nonce and
/// the body together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    /// The name of the computer it is for, as its launcher says it ([`crate::online::computer`]).
    pub to: String,
    /// When it was signed, by the signer's clock: seconds since the epoch.
    pub at: u64,
    pub nonce: [u8; NONCE],
    pub body: Vec<u8>,
    pub signature: [u8; 64],
}

impl Envelope {
    /// `order` for `to`, signed under the key.
    pub fn sealed(
        seed: &[u8; 32],
        to: &str,
        order: &Order,
        at: u64,
        nonce: [u8; NONCE],
    ) -> Result<Envelope, String> {
        let body = serde_json::to_vec(order).map_err(|e| e.to_string())?;
        let mut sealed = Envelope {
            to: to.to_owned(),
            at,
            nonce,
            signature: [0; 64],
            body,
        };
        sealed.signature = sign(seed, &sealed.message())?;
        Ok(sealed)
    }

    fn message(&self) -> Vec<u8> {
        let mut message = (self.to.len() as u16).to_be_bytes().to_vec();
        message.extend_from_slice(self.to.as_bytes());
        message.extend_from_slice(&self.at.to_be_bytes());
        message.extend_from_slice(&self.nonce);
        message.extend_from_slice(&self.body);
        message
    }

    /// The order's line in a mailbox.
    pub fn line(&self) -> String {
        format!(
            "{MARK} {} {} {} {} {}",
            self.to,
            self.at,
            crate::totp::hex(&self.nonce),
            crate::totp::hex(&self.signature),
            base64::engine::general_purpose::STANDARD.encode(&self.body)
        )
    }

    /// The order in a line of a mailbox. `None` for a line of another kind.
    pub fn read(line: &str) -> Option<Envelope> {
        let mut words = line.split_whitespace();
        if words.next()? != MARK {
            return None;
        }
        let to = words.next()?.to_owned();
        let at = words.next()?.parse().ok()?;
        let nonce: [u8; NONCE] = crate::totp::unhex(words.next()?)?.try_into().ok()?;
        let signature: [u8; 64] = crate::totp::unhex(words.next()?)?.try_into().ok()?;
        let body = base64::engine::general_purpose::STANDARD
            .decode(words.next()?)
            .ok()?;
        if words.next().is_some() {
            return None;
        }
        Some(Envelope {
            to,
            at,
            nonce,
            signature,
            body,
        })
    }

    fn order(&self) -> Result<Order, String> {
        serde_json::from_slice(&self.body).map_err(|_| tr("This is not an order.").to_string())
    }
}

/// The signature of `message` under the key.
fn sign(seed: &[u8; 32], message: &[u8]) -> Result<[u8; 64], String> {
    Ok(pair(seed)?.sign(message).as_ref().try_into().unwrap())
}

/// The nonces of the orders taken, the last [`REMEMBER`].
#[derive(Default)]
pub struct Seen(Vec<[u8; NONCE]>);

impl Seen {
    /// Whether `nonce` was not taken yet, and it is taken now.
    pub fn fresh(&mut self, nonce: &[u8; NONCE]) -> bool {
        if self.0.contains(nonce) {
            return false;
        }
        if self.0.len() >= REMEMBER {
            self.0.remove(0);
        }
        self.0.push(*nonce);
        true
    }
}

/// What a launcher answered to one order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// The order's nonce, in hexadecimal.
    pub nonce: String,
    /// `{"ok": …}`, or `{"error": "…"}` when the order is not the administration's, waited too
    /// long, or could not be done.
    pub said: Value,
}

/// The mailboxes of the club's folder, for one computer: [`crate::club::root`]'s `online\`, where
/// the installer lets students write. `admin\` they read only, so nothing of theirs goes there.
pub struct Post {
    folder: PathBuf,
    computer: String,
}

impl Post {
    /// The mailboxes of the club at `root`, for the computer named.
    pub fn new(root: &Path, computer: &str) -> Self {
        Self {
            folder: root.join(crate::club::ONLINE_DIR),
            computer: computer.to_owned(),
        }
    }

    /// The mailboxes of the club at `root`, for the computer this launcher runs on.
    pub fn here(root: &Path) -> Self {
        Self::new(root, &crate::online::computer())
    }

    /// The file of the orders waiting for this computer.
    pub fn orders_file(&self) -> PathBuf {
        self.folder
            .join(ORDERS)
            .join(format!("{}.hc1", self.computer))
    }

    /// The file of what this computer's launcher answered.
    pub fn answers_file(&self) -> PathBuf {
        self.folder
            .join(ANSWERS)
            .join(format!("{}.json", self.computer))
    }

    /// The orders waiting for this computer, each line of its file that is one. A file that is
    /// not there, or cannot be read, says none.
    pub fn orders(&self) -> Vec<Envelope> {
        fs::read_to_string(self.orders_file())
            .unwrap_or_default()
            .lines()
            .filter_map(Envelope::read)
            .collect()
    }

    /// Replaces the orders waiting for this computer: the administration's side.
    pub fn leave(&self, orders: &[Envelope]) -> Result<(), String> {
        fs::create_dir_all(self.folder.join(ORDERS)).map_err(|e| e.to_string())?;
        let text = orders
            .iter()
            .map(Envelope::line)
            .collect::<Vec<_>>()
            .join("\n");
        written(&self.orders_file(), &text)
    }

    /// Keeps `said`, the answer to the order of `nonce`, with what was answered before: the
    /// oldest are left out past [`KEPT`]. Written whole, for the administration to read.
    pub fn answer(&self, nonce: &[u8; NONCE], said: &Value) -> Result<(), String> {
        let mut replies = self.answers();
        replies.push(Reply {
            nonce: crate::totp::hex(nonce),
            said: said.clone(),
        });
        let text = serde_json::to_string(&replies[replies.len().saturating_sub(KEPT)..])
            .map_err(|e| e.to_string())?;
        fs::create_dir_all(self.folder.join(ANSWERS)).map_err(|e| e.to_string())?;
        written(&self.answers_file(), &text)
    }

    /// What this computer's launcher answered, the oldest first. A file that is not there, or
    /// that cannot be read, says nothing.
    pub fn answers(&self) -> Vec<Reply> {
        fs::read_to_string(self.answers_file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }
}

/// `text` as the whole of `path`: a temporary file beside, flushed, then renamed into place, so
/// that nobody reads half of it.
fn written(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write as _;
    let partial = path.with_extension("tmp");
    let mut file = fs::File::create(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    let put = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("{}: {e}", partial.display()));
    drop(file);
    put?;
    fs::rename(&partial, path).map_err(|e| {
        let _ = fs::remove_file(&partial);
        format!("{}: {e}", path.display())
    })
}

/// Does what the orders waiting for this computer ask, and answers each once. Marked as taken
/// before it is done: an order whose answer could not be written is not done again.
pub fn take(post: &Post, key: &[u8; 32], seen: &mut Seen, now: u64) -> Vec<Value> {
    let mut said = Vec::new();
    for envelope in post.orders() {
        if !seen.fresh(&envelope.nonce) {
            continue;
        }
        let answer = answered(&envelope, &post.computer, key, now);
        let _ = post.answer(&envelope.nonce, &answer);
        said.push(answer);
    }
    said
}

/// What a launcher answers to an order: `{"ok": …}`, or `{"error": "…"}`.
pub fn answered(envelope: &Envelope, computer: &str, key: &[u8; 32], now: u64) -> Value {
    match done(envelope, computer, key, now) {
        Ok(ok) => json!({ "ok": ok }),
        Err(error) => json!({ "error": error }),
    }
}

fn done(envelope: &Envelope, computer: &str, key: &[u8; 32], now: u64) -> Result<Value, String> {
    if envelope.to != computer {
        return Err(tr("The order is for another computer.").to_string());
    }
    if !verified(key, &envelope.message(), &envelope.signature) {
        return Err(tr("The order is not the administration's.").to_string());
    }
    if now.abs_diff(envelope.at) > LATE {
        return Err(tr(
            "The order waited too long, or comes from a clock too far from this computer's.",
        )
        .to_string());
    }
    execute(&envelope.order()?)
}

/// Does what the order asks on this computer.
pub fn execute(order: &Order) -> Result<Value, String> {
    let found = |named: &str| {
        let entry = servers::list()
            .into_iter()
            .find(|entry| entry.name == named)
            .ok_or_else(|| {
                trf(
                    "No server of this computer is named {name}.",
                    &[("name", named)],
                )
            })?;
        let tag = crate::backend::installed()
            .into_iter()
            .next()
            .ok_or_else(|| tr("No game build is installed in the club's folder.").to_string())?;
        Ok::<_, String>((entry, tag))
    };
    let running = |entry: &servers::Entry| {
        servers::Api::open(&entry.dir).ok_or_else(|| tr("The server isn't running.").to_string())
    };
    match order {
        Order::Servers => Ok(Value::Array(
            servers::list()
                .iter()
                .map(|entry| {
                    let status = servers::status(&entry.dir);
                    json!({
                        "name": entry.name,
                        "running": status.running(),
                        "phase": status.phase,
                        "port": servers::port_of(&entry.dir),
                        "players": status.players.iter().map(|who| who.name.clone()).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        )),
        Order::Console { server, line } => {
            Ok(json!({ "lines": running(&found(server)?.0)?.command(line)? }))
        }
        Order::Log { server, lines } => Ok(json!({
            "lines": servers::log_tail(&found(server)?.0.dir, (*lines).min(1000))
        })),
        Order::Stop { server } => {
            let (entry, tag) = found(server)?;
            // The running server's API first; when it can't be reached or refuses, the
            // supervisor's own command, whose error is the answer.
            let by_api = servers::Api::open(&entry.dir)
                .is_some_and(|api| api.call("POST", "/api/v1/stop", None).is_ok());
            if by_api {
                return Ok(Value::Null);
            }
            servers::run_streamed(&tag, &entry.dir, &["stop"], &|_line: String| {})
                .map_err(|problem| problem.message)?;
            Ok(Value::Null)
        }
        Order::Restart { server } => {
            let (entry, tag) = found(server)?;
            servers::let_in(&tag, &|_line| (), &|_why| ());
            // A restart reads the server's lists again: they are set right before.
            servers::prepare_run(&tag, &entry.dir);
            let by_api = servers::Api::open(&entry.dir)
                .is_some_and(|api| api.call("POST", "/api/v1/restart", None).is_ok());
            if by_api {
                return Ok(Value::Null);
            }
            woken(&tag, &entry.dir)
        }
        Order::Operator { server, player } => {
            if !crate::club_state::is_name(player) {
                return Err(trf(
                    "{player} is not a name the game takes.",
                    &[("player", player)],
                ));
            }
            Ok(json!({ "lines": running(&found(server)?.0)?.command(&format!("op {player}"))? }))
        }
    }
}

/// How long an order that starts a server waits for the server to show life or give up.
const SHOW: Duration = Duration::from_secs(8);

/// Starts the server in `dir` as the window's button does: the launcher owns it from now on
/// (it stops it when it closes), and the start runs on a thread that lives as long as the
/// server.
fn woken(tag: &str, dir: &Path) -> Result<Value, String> {
    servers::started(dir);
    let (tag, dir) = (tag.to_owned(), dir.to_path_buf());
    let (said, heard) = mpsc::channel();
    let started = dir.clone();
    std::thread::spawn(move || {
        let _ = said.send(servers::run_managed(
            &tag,
            &started,
            &["start"],
            &|_line: String| {},
        ));
    });
    let until = Instant::now() + SHOW;
    loop {
        match heard.try_recv() {
            Ok(Ok(())) => {
                return Err(tr("The server started, and stopped again at once.").to_string())
            }
            Ok(Err(problem)) => return Err(problem.message),
            Err(TryRecvError::Disconnected) => {
                return Err(tr("The server could not be started.").to_string())
            }
            Err(TryRecvError::Empty) => {}
        }
        if servers::status(&dir).running() || Instant::now() >= until {
            return Ok(Value::Null);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

static WATCHING: OnceLock<std::thread::JoinHandle<()>> = OnceLock::new();

/// From now on this launcher looks in its mailbox and does what the administration asks, on a
/// thread of its own, from the first call on: often from an order for [`AWAKE`], else seldom.
/// A club whose administration signed no key is written nothing.
pub fn watch() {
    WATCHING.get_or_init(|| {
        std::thread::spawn(|| {
            let post = Post::here(&crate::club::root());
            let mut seen = Seen::default();
            let mut awake = Option::<Instant>::None;
            loop {
                if let Some(key) = key() {
                    if !take(&post, &key, &mut seen, crate::totp::now()).is_empty() {
                        awake = Some(Instant::now());
                    }
                }
                let often = awake.is_some_and(|at| at.elapsed() < AWAKE);
                std::thread::sleep(if often { OFTEN } else { SELDOM });
            }
        })
    });
}

/// How long the administration waits for a launcher's answer: an order that starts a server
/// is the longest.
pub const PATIENCE: Duration = Duration::from_secs(25);

/// An order the administration sent, and waits for the answer of.
struct Waiting {
    envelope: Envelope,
    since: Instant,
}

/// What came of an order the administration sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The computer it was sent to.
    pub computer: String,
    /// The order.
    pub order: Order,
    /// What the launcher answered, or why nothing came.
    pub result: Result<Value, String>,
}

/// The administration's side of the mailboxes: the orders it sent and waits for.
pub struct Dispatch {
    root: PathBuf,
    seed: [u8; 32],
    /// How long an answer is waited for.
    pub patience: Duration,
    waiting: Vec<Waiting>,
}

impl Dispatch {
    /// For the club at `root`, signing under `seed`.
    pub fn new(root: &Path, seed: &[u8; 32]) -> Self {
        Self {
            root: root.to_path_buf(),
            seed: *seed,
            patience: PATIENCE,
            waiting: Vec::new(),
        }
    }

    /// How many answers are still waited for.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Sends `order` to each of `computers`: signed, for that computer, stamped now.
    pub fn send(&mut self, computers: &[String], order: &Order) -> Result<(), String> {
        for computer in computers {
            let envelope = Envelope::sealed(
                &self.seed,
                computer,
                order,
                crate::totp::now(),
                crate::totp::drawn_bytes(),
            )?;
            let waiting = Waiting {
                envelope,
                since: Instant::now(),
            };
            self.waiting.push(waiting);
            if let Err(why) = self.leave(computer) {
                self.waiting.pop();
                return Err(why);
            }
        }
        Ok(())
    }

    /// The orders still waited for, for `computer`, into its mailbox.
    fn leave(&self, computer: &str) -> Result<(), String> {
        let orders: Vec<Envelope> = self
            .waiting
            .iter()
            .filter(|waiting| waiting.envelope.to == computer)
            .map(|waiting| waiting.envelope.clone())
            .collect();
        let post = Post::new(&self.root, computer);
        if orders.is_empty() {
            return match fs::remove_file(post.orders_file()) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("{}: {e}", post.orders_file().display())),
            };
        }
        post.leave(&orders)
    }

    /// Reads what the launchers answered since, and gives up on the orders that waited longer
    /// than [`Dispatch::patience`]. An order is taken from its mailbox once it came to an end.
    pub fn collect(&mut self) -> Vec<Outcome> {
        let computers: BTreeSet<String> = self
            .waiting
            .iter()
            .map(|waiting| waiting.envelope.to.clone())
            .collect();
        let answers: HashMap<String, Vec<Reply>> = computers
            .iter()
            .map(|computer| {
                let replies = Post::new(&self.root, computer).answers();
                (computer.clone(), replies)
            })
            .collect();
        let patience = self.patience;
        let mut touched = Vec::new();
        let mut done = Vec::new();
        self.waiting.retain(|waiting| {
            let computer = waiting.envelope.to.as_str();
            let answered = answers[computer]
                .iter()
                .find(|reply| reply.nonce == crate::totp::hex(&waiting.envelope.nonce));
            let end = match answered {
                Some(reply) => match reply.said.get("error") {
                    Some(error) => Err(error.as_str().unwrap_or_default().to_string()),
                    None => Ok(reply.said["ok"].clone()),
                },
                None if waiting.since.elapsed() > patience => Err(tr(
                    "The launcher of this computer answered nothing: it is off, or its folder \
                     of the club is not the same.",
                )
                .to_string()),
                None => return true,
            };
            touched.push(computer.to_owned());
            if let Ok(order) = waiting.envelope.order() {
                done.push(Outcome {
                    computer: computer.to_owned(),
                    order,
                    result: end,
                });
            }
            false
        });
        for computer in touched {
            let _ = self.leave(&computer);
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [0x42; 32];
    const MINE: &str = "PC-CLUB";

    fn said(value: &Value) -> String {
        value["error"].as_str().unwrap_or_default().to_string()
    }

    /// RFC 8032's first key: the document built from a seed is the key it names.
    #[test]
    fn the_key_is_the_one_rfc_8032_names() {
        let seed: [u8; 32] =
            crate::totp::unhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
                .unwrap()
                .try_into()
                .unwrap();
        assert_eq!(
            crate::totp::hex(&public(&seed)),
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );
        assert_eq!(
            crate::totp::hex(&sign(&seed, b"").unwrap()),
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
        );
    }

    /// An order travels as a line and reads back the same. In a mailbox: a good order is done
    /// and answered, once; one changed on the way, signed by another key, for another computer,
    /// that waited too long or that is no order is answered for what it is, and done not at all.
    #[test]
    fn an_order_is_done_once_and_only_from_the_administration() {
        let order = Order::Console {
            server: "Mon serveur".into(),
            line: "say bonjour".into(),
        };
        let sealed = Envelope::sealed(&SEED, MINE, &order, 1_000, [1; NONCE]).unwrap();
        let read = Envelope::read(&sealed.line()).unwrap();
        assert_eq!(read, sealed);
        assert_eq!(read.order().unwrap(), order);
        assert!(verified(
            &public(&SEED),
            &sealed.message(),
            &sealed.signature
        ));
        assert!(!verified(
            &public(&[1; 32]),
            &sealed.message(),
            &sealed.signature
        ));
        assert!(Envelope::read("nothing").is_none());
        assert!(Envelope::read(&format!("XX {}", &sealed.line()[4..])).is_none());

        let later = Envelope::sealed(&SEED, MINE, &order, 1_000, [2; NONCE]).unwrap();
        let mut tampered = later.clone();
        tampered.body[3] = b'X';
        assert!(!verified(
            &public(&SEED),
            &tampered.message(),
            &tampered.signature
        ));
        let elsewhere = Envelope::sealed(&SEED, "PC-AUTRE", &order, 1_000, [3; NONCE]).unwrap();
        let old = Envelope::sealed(&SEED, MINE, &order, 1_000 - LATE - 1, [4; NONCE]).unwrap();
        let strangers = Envelope::sealed(&[1; 32], MINE, &order, 1_000, [5; NONCE]).unwrap();
        let unsigned = Envelope {
            to: MINE.into(),
            at: 1_000,
            nonce: [6; NONCE],
            body: b"{".to_vec(),
            signature: [0; 64],
        };
        let lines: Vec<String> = [
            sealed.line(),
            tampered.line(),
            elsewhere.line(),
            old.line(),
            strangers.line(),
            unsigned.line(),
            "hello".into(),
        ]
        .into_iter()
        .collect();
        let root = tempfile::tempdir().unwrap();
        let post = Post::new(root.path(), MINE);
        assert!(post.orders().is_empty());
        fs::create_dir_all(post.orders_file().parent().unwrap()).unwrap();
        fs::write(post.orders_file(), lines.join("\n")).unwrap();
        assert_eq!(post.orders().len(), 6);

        let key = public(&SEED);
        let mut seen = Seen::default();
        let answers = take(&post, &key, &mut seen, 1_000 + LATE);
        let expected = [
            "No server of this computer is named Mon serveur.",
            "The order is not the administration's.",
            "The order is for another computer.",
            "The order waited too long, or comes from a clock too far from this computer's.",
            "The order is not the administration's.",
            "The order is not the administration's.",
        ]
        .map(|line| crate::i18n::tr_in(crate::i18n::current(), line).to_string());
        assert_eq!(answers.iter().map(said).collect::<Vec<_>>(), expected);
        // What was answered stays for the administration, each order once.
        let replies = post.answers();
        assert_eq!(replies.len(), 6);
        assert_eq!(replies[0].nonce, crate::totp::hex(&[1; NONCE]));
        assert_eq!(said(&replies[2].said), expected[2]);
        assert!(take(&post, &key, &mut seen, 1_000 + LATE).is_empty());
        assert_eq!(post.answers().len(), 6);
    }

    /// Only a name the game takes is made an operator.
    #[test]
    fn only_a_name_is_made_an_operator() {
        let order = Order::Operator {
            server: "Mon serveur".into(),
            player: "Marie; ban Jean".into(),
        };
        assert!(execute(&order).unwrap_err().contains("Marie; ban Jean"));
    }

    /// The administration sends, a launcher takes and answers, the administration reads the
    /// answer and the order leaves the mailbox. A computer that answers nothing is said so
    /// once the administration has waited enough.
    #[test]
    fn the_administration_and_a_launcher_write_to_each_other_in_the_club_s_folder() {
        let root = tempfile::tempdir().unwrap();
        let mut dispatch = Dispatch::new(root.path(), &SEED);
        let post = Post::new(root.path(), MINE);
        dispatch
            .send(&[MINE.to_owned(), "PC-AUTRE".into()], &Order::Servers)
            .unwrap();
        assert_eq!(dispatch.waiting(), 2);
        assert_eq!(post.orders().len(), 1);
        assert_eq!(Post::new(root.path(), "PC-AUTRE").orders().len(), 1);

        let mut seen = Seen::default();
        assert_eq!(
            take(&post, &public(&SEED), &mut seen, crate::totp::now())[0]["ok"],
            Value::Array(vec![])
        );
        let done = dispatch.collect();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].computer, MINE);
        assert_eq!(done[0].order, Order::Servers);
        assert_eq!(done[0].result.as_ref().unwrap(), &Value::Array(vec![]));
        assert!(post.orders().is_empty(), "the order leaves once answered");
        assert_eq!(dispatch.collect().len(), 0);
        assert_eq!(dispatch.waiting(), 1);

        dispatch.patience = Duration::ZERO;
        let done = dispatch.collect();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].computer, "PC-AUTRE");
        assert!(done[0]
            .result
            .as_ref()
            .unwrap_err()
            .contains("answered nothing"));
        assert_eq!(dispatch.waiting(), 0);
        assert!(Post::new(root.path(), "PC-AUTRE").orders().is_empty());
    }

    /// A launcher keeps but the last answers for the administration to read.
    #[test]
    fn a_launcher_keeps_the_last_answers_only() {
        let root = tempfile::tempdir().unwrap();
        let post = Post::new(root.path(), MINE);
        for at in 0..KEPT + 3 {
            post.answer(&[at as u8; NONCE], &json!({ "ok": at }))
                .unwrap();
        }
        let replies = post.answers();
        assert_eq!(replies.len(), KEPT);
        assert_eq!(replies[0].nonce, crate::totp::hex(&[3; NONCE]));
        assert_eq!(
            replies[KEPT - 1].nonce,
            crate::totp::hex(&[(KEPT + 2) as u8; NONCE])
        );
    }
}
