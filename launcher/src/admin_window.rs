//! The club's administration's window (`HorizonClubLauncher.exe --admin`, which
//! `admin\HorizonClubAdmin.exe` starts; docs/school-edition/admin.md). Its door is
//! `horizon_launcher::admin_door`: the code of the application, the master code once three were
//! missed, the first set-up with its picture to scan. Once it is open, three pages: the servers
//! of the room, each taken by its console from afar (`agent`); the students; the club.
use super::line_edit::{self, Key};
use super::*;
use crate::glass_ui::{self as ui};
use horizon_launcher::admin_door::{self, Ask, Door, Known};
use horizon_launcher::agent::{Dispatch, Order, Outcome};
use horizon_launcher::club_state::State;
use horizon_launcher::online::Person;
use horizon_theme::glass::ink;
use std::collections::{BTreeMap, BTreeSet};

#[path = "admin_pages.rs"]
mod pages;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Servers,
    Students,
    Club,
}

/// A server of a computer, as its launcher told of it.
#[derive(Clone, Debug, PartialEq)]
struct Remote {
    name: String,
    running: bool,
    phase: String,
    port: Option<u16>,
    players: Vec<String>,
}

struct Computer {
    /// Its servers, or why its launcher told of none.
    servers: Result<Vec<Remote>, String>,
    /// What its console said, the oldest first.
    log: Vec<String>,
}

impl Default for Computer {
    fn default() -> Self {
        Self {
            servers: Err(String::new()),
            log: Vec::new(),
        }
    }
}

/// The administration's window.
pub(crate) struct Admin {
    theme: Theme,
    door: Door,
    /// Who the picture to scan names the key for: the club's name.
    account: String,
    code: line_edit::LineEdit,
    code_focus: FocusHandle,
    /// What the last code said at the door came to.
    refused: Option<String>,
    /// The picture to scan, for the secret last drawn.
    qr: Option<std::sync::Arc<gpui::RenderImage>>,
    qr_secret: Option<Vec<u8>>,
    page: Page,
    club: Result<State, String>,
    /// Who has the launcher open now.
    people: Vec<Person>,
    known: BTreeMap<String, Known>,
    computers: BTreeMap<String, Computer>,
    /// The computer whose servers are shown.
    picked: Option<String>,
    /// The server of it the buttons act on.
    chosen: Option<String>,
    dispatch: Option<Dispatch>,
    command: line_edit::LineEdit,
    command_focus: FocusHandle,
    name: line_edit::LineEdit,
    name_focus: FocusHandle,
    /// What the last button came to, said on the page.
    note: Option<String>,
    /// The student chosen on the Students page, by identifier.
    student: Option<String>,
    computers_scroll: Scrollbar,
    students_scroll: Scrollbar,
    club_scroll: Scrollbar,
    log_scroll: Scrollbar,
    scale: f32,
    looked: Instant,
    /// A try of the console nobody sits at (`HORIZON_ADMIN_TRY=console`): the first server a
    /// computer answers with is asked for its console and its log, as the buttons ask.
    try_console: bool,
    _appearance: Subscription,
}

/// How often the window looks again: the answers of the launchers, and every five seconds who
/// is there and what each computer hosts.
const LOOK: Duration = Duration::from_millis(400);
const AGAIN: Duration = Duration::from_secs(5);
/// Lines of a console kept.
const LOG: usize = 400;

/// Whether the window asked for is the administration's.
pub(crate) fn wanted() -> bool {
    std::env::args().skip(1).any(|arg| arg == "--admin")
}

impl Admin {
    fn theme(window: &Window) -> Theme {
        crate::theme::from_settings(&Settings::load(), window.appearance())
    }

    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.theme = Self::theme(window);
            cx.notify();
        });
        let root = horizon_launcher::club::root();
        // The window speaks the club's language, as the launchers do.
        if let Ok(config) = horizon_launcher::config::Config::load() {
            horizon_launcher::i18n::set(Settings::load().language(config.club.language));
        }
        let mut door = Door::at(&root);
        door.arrive();
        // A try of the window nobody sits at (`HORIZON_ADMIN_TRY`): the door is opened as its
        // hook says, and a page may be named (`students`, `club`). Set only for a try.
        let tried = std::env::var("HORIZON_ADMIN_TRY").ok();
        if let Some(what) = &tried {
            door.tried(what);
        }
        let account = horizon_launcher::config::Config::load()
            .map(|config| config.club.name)
            .unwrap_or_else(|_| "Horizon Club".to_string());
        let club = door.club();
        let known = admin_door::known(&root);
        let mut this = Self {
            theme: Self::theme(window),
            door,
            account,
            code: line_edit::LineEdit::new(String::new(), 6, 6),
            code_focus: cx.focus_handle(),
            refused: None,
            qr: None,
            qr_secret: None,
            page: match tried.as_deref() {
                Some("students") => Page::Students,
                Some("club") => Page::Club,
                _ => Page::Servers,
            },
            club,
            people: Vec::new(),
            known,
            computers: BTreeMap::new(),
            picked: None,
            chosen: None,
            dispatch: None,
            command: line_edit::LineEdit::new(String::new(), 200, 60),
            command_focus: cx.focus_handle(),
            name: line_edit::LineEdit::new(String::new(), 16, 16),
            name_focus: cx.focus_handle(),
            note: None,
            student: None,
            computers_scroll: Scrollbar::default(),
            students_scroll: Scrollbar::default(),
            club_scroll: Scrollbar::default(),
            log_scroll: Scrollbar::default(),
            scale: 1.,
            looked: Instant::now(),
            try_console: tried.as_deref() == Some("console"),
            _appearance: appearance,
        };
        this.opened();
        window.focus(&this.code_focus, cx);
        // What the launchers answered, four times a second; the club's files, off this thread,
        // every five seconds: a slow share never holds the window.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(LOOK).await;
            let again = match this.update(cx, |this, cx| this.tick(cx)) {
                Ok(again) => again,
                Err(_) => break,
            };
            if !again {
                continue;
            }
            let (read_root, read_dir) = (root.clone(), horizon_launcher::club::online_dir());
            let read = cx
                .background_spawn(async move {
                    (
                        Door::at(&read_root).club(),
                        horizon_launcher::online::people(&read_dir, ""),
                        admin_door::known(&read_root),
                    )
                })
                .await;
            if this
                .update(cx, |this, cx| {
                    this.looked = Instant::now();
                    this.slow_tick(read, &root, cx);
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
        this
    }

    /// Whether the club's files are to be read again.
    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        // The picture to scan, for the secret drawn and not shown yet, once the window knows how
        // many pixels a point is.
        let secret = self.door.drawn().and_then(|drawn| drawn.secret.clone());
        if secret.is_some() && secret != self.qr_secret {
            self.qr = secret
                .as_deref()
                .and_then(|secret| admin_door_qr(secret, &self.account, self.scale));
            self.qr_secret = secret;
        }
        if let Some(dispatch) = &mut self.dispatch {
            let came = dispatch.collect();
            for outcome in came {
                self.came(outcome);
            }
        }
        cx.notify();
        self.looked.elapsed() >= AGAIN
    }

    /// The club's files as they were read: who is there, what the administration says, who came.
    fn slow_tick(
        &mut self,
        read: (Result<State, String>, Vec<Person>, BTreeMap<String, Known>),
        root: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        if self.dispatch.is_none() {
            return;
        }
        (self.club, self.people, self.known) = read;
        self.remember(root);
        if self.page == Page::Servers {
            let computers: Vec<String> = self
                .people
                .iter()
                .map(|person| person.computer.clone())
                .filter(|computer| !computer.is_empty())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            if !computers.is_empty() {
                self.send(&computers, &Order::Servers);
            }
        }
        cx.notify();
    }

    /// Keeps who was seen, by identifier, where only the supervisor reads.
    fn remember(&self, root: &std::path::Path) {
        let seen: Vec<(String, Known)> = self
            .people
            .iter()
            .filter(|person| !person.id.is_empty())
            .map(|person| {
                (
                    person.id.clone(),
                    Known {
                        name: person.name.clone(),
                        computer: person.computer.clone(),
                        seen: person.at,
                    },
                )
            })
            .collect();
        let _ = admin_door::remember(root, seen);
    }

    fn send(&mut self, computers: &[String], order: &Order) {
        if let Some(dispatch) = &mut self.dispatch {
            if let Err(why) = dispatch.send(computers, order) {
                self.note = Some(why);
            }
        }
    }

    fn came(&mut self, outcome: Outcome) {
        let computer = outcome.computer;
        let said = outcome.result;
        let order = outcome.order;
        match &order {
            Order::Servers => {
                let told = said.map(|value| {
                    value
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|server| Remote {
                            name: server["name"].as_str().unwrap_or_default().to_string(),
                            running: server["running"] == true,
                            phase: server["phase"].as_str().unwrap_or_default().to_string(),
                            port: server["port"]
                                .as_u64()
                                .and_then(|port| u16::try_from(port).ok()),
                            players: server["players"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|who| who.as_str().map(str::to_string))
                                .collect(),
                        })
                        .collect()
                });
                let entry = self.computers.entry(computer.clone()).or_default();
                entry.servers = told;
                let asked = self.try_console && entry.log.is_empty();
                let server = entry
                    .servers
                    .as_ref()
                    .ok()
                    .and_then(|servers| servers.first())
                    .map(|server| server.name.clone());
                if let (true, Some(server)) = (asked, server) {
                    // Its console is shown, as a click on the server would.
                    self.picked = Some(computer.clone());
                    self.chosen = Some(server.clone());
                    self.said(&computer, "> list".to_string());
                    self.send(
                        std::slice::from_ref(&computer),
                        &Order::Console {
                            server: server.clone(),
                            line: "list".to_owned(),
                        },
                    );
                    self.send(
                        std::slice::from_ref(&computer),
                        &Order::Log { server, lines: 40 },
                    );
                }
            }
            Order::Log { .. } | Order::Console { .. } | Order::Operator { .. } => {
                if let Order::Operator { player, .. } = &order {
                    let line = trf("Operator: {player}", &[("player", player)]).to_string();
                    self.said(&computer, line);
                }
                match said {
                    Ok(value) => {
                        for line in lines(&value) {
                            self.said(&computer, line);
                        }
                    }
                    Err(why) => self.said(&computer, why),
                }
            }
            Order::Stop { server: _ } | Order::Restart { server: _ } => {
                match said {
                    Ok(_) => self.send(std::slice::from_ref(&computer), &Order::Servers),
                    Err(why) => self.note = Some(format!("{}: {why}", computer)),
                };
            }
        }
    }

    /// A line in a computer's console: what its launcher answered, or what was sent to it, at
    /// once. The last [`LOG`] stay.
    fn said(&mut self, computer: &str, line: String) {
        let log = &mut self.computers.entry(computer.to_string()).or_default().log;
        log.push(line);
        let beyond = log.len().saturating_sub(LOG);
        log.drain(..beyond);
    }

    fn give(&mut self, cx: &mut Context<Self>) {
        let said = self.code.text().to_string();
        let master = matches!(self.door.ask(), Ask::UnlockMaster | Ask::NewPhone);
        let came = if master {
            self.door.master(&said)
        } else {
            self.door.code(&said)
        };
        self.code.set(String::new());
        self.refused = came.err();
        self.opened();
        cx.notify();
    }

    /// The door is open: the orders to the launchers are signed, and the club's files are read.
    fn opened(&mut self) {
        if self.door.ask() == &Ask::Open && self.dispatch.is_none() {
            let root = self.door.root().to_path_buf();
            self.dispatch = self.door.signing().map(|key| Dispatch::new(&root, &key));
            self.club = self.door.club();
            self.known = admin_door::known(&root);
        }
    }

    // ----- The door ----------------------------------------------------------------------------

    /// A master code drawn, shown until it is noted: at the door and over the open window.
    fn master_note(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let master = self.door.drawn()?.master.clone()?;
        let mut note = ui::card("admin-master", 16., t)
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(18.))
            .cursor_default()
            .child(ui::text(13., FontWeight::MEDIUM, ink::BODY).child(tr(
                "Master code: note it now. It is shown only once, and it is the only way \
                 to open the club again after three codes missed.",
            )))
            .child(
                ui::text(40., FontWeight::SEMIBOLD, ink::FULL)
                    .font_family(theme::MONO)
                    .child(master),
            );
        if matches!(self.door.ask(), Ask::Code | Ask::Open) {
            note = note.child(
                button("admin-noted", "I noted the code", Kind::Secondary, t).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.door.noted();
                        cx.notify();
                    }),
                ),
            );
        }
        Some(note.into_any_element())
    }

    fn door_view(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let ask = self.door.ask().clone();
        let focused = self.code_focus.is_focused(window);
        let refused = self.refused.is_some();
        let mut card = ui::dialog_plate(24.)
            .flex()
            .flex_col()
            .gap(px(16.))
            .w(px(
                500_f32.min(f32::from(window.viewport_size().width) - 48.)
            ))
            .p(px(32.))
            .child(
                ui::text(13., FontWeight::MEDIUM, ink::NOTE).child(tr("The club's administration")),
            )
            .child(ui::text(28., FontWeight::SEMIBOLD, ink::FULL).child(self.account.clone()));

        if let Some(note) = self.master_note(t, cx) {
            card = card.child(note);
        }

        let (label, placeholder, go) = match &ask {
            Ask::First => (None, None, None),
            Ask::Denied(_) => (None, None, None),
            Ask::Code => (
                Some("The code the application shows"),
                Some("Six digits"),
                Some("Open"),
            ),
            Ask::UnlockCode => (
                Some("The code the application shows"),
                Some("Six digits"),
                Some("Continue"),
            ),
            Ask::UnlockMaster | Ask::NewPhone => (
                Some("The master code"),
                Some("Six digits"),
                Some("Continue"),
            ),
            Ask::Confirm => (
                Some("The code the application shows now"),
                Some("Six digits"),
                Some("Confirm"),
            ),
            Ask::Open => (None, None, None),
        };
        let said = match &ask {
            Ask::First => Some(tr(
                "This club's administration was never set up. The first set-up draws the keys: \
                 a master code to note, and a code of six digits for an authenticator \
                 application. Do it from the supervisor's session, and with nobody else at the \
                 keyboard.",
            )
            .to_string()),
            Ask::Denied(why) => Some(why.clone()),
            Ask::Code => Some(tr(
                "Each time it starts, the administration asks for the code your authenticator \
                 application shows.",
            )
            .to_string()),
            Ask::UnlockCode => Some(tr(
                "The club is locked: three codes were missed. Nobody plays until the \
                 application's code, then the master code, open it again.",
            )
            .to_string()),
            Ask::UnlockMaster => Some(tr(
                "The application's code is good. Now the master code, noted when the \
                 administration was set up, or when the club was last opened again.",
            )
            .to_string()),
            Ask::NewPhone => Some(tr(
                "For a new telephone, the master code: a new key is drawn for the application, \
                 and three codes missed here lock the club as anywhere.",
            )
            .to_string()),
            Ask::Confirm => Some(tr(
                "Scan the picture with the authenticator application, then type the code it \
                 shows: the telephone has the key then.",
            )
            .to_string()),
            Ask::Open => None,
        };
        card = card
            .children(said.map(|said| ui::text(14., FontWeight::NORMAL, ink::BODY).child(said)));

        if ask == Ask::Confirm {
            if let Some(qr) = self.qr.clone() {
                card = card.child(
                    div().flex().justify_center().child(
                        div()
                            .p(px(12.))
                            .rounded(px(16.))
                            .bg(gpui::white())
                            .child(gpui::img(qr).size(px(236.))),
                    ),
                );
            }
        }
        if ask == Ask::First {
            card = card.child(
                button(
                    "admin-set-up",
                    "Set the administration up",
                    Kind::Primary,
                    t,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.refused = this.door.set_up().err();
                    cx.notify();
                })),
            );
        }
        if let (Some(label), Some(placeholder), Some(go)) = (label, placeholder, go) {
            let field = ui::field(focused, refused)
                .id("admin-code")
                .track_focus(&self.code_focus)
                .cursor_text()
                .flex_1()
                .child(div().flex_1().min_w_0().child(line_edit::content(
                    &self.code,
                    t,
                    focused,
                    false,
                    false,
                    placeholder,
                )))
                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                    match line_edit::handle(&mut this.code, ev, cx) {
                        Key::Enter => this.give(cx),
                        Key::Escape if this.door.can_go_back() => {
                            this.door.back();
                            this.refused = None;
                        }
                        Key::Edited => {
                            let digits: String = this
                                .code
                                .text()
                                .chars()
                                .filter(|c| c.is_ascii_digit())
                                .collect();
                            if digits != this.code.text() {
                                this.code.set(digits);
                            }
                            this.refused = None;
                        }
                        Key::Pass => return,
                        _ => {}
                    }
                    cx.stop_propagation();
                    cx.notify();
                }));
            let field = line_edit::mouse(field, cx, |this| &mut this.code);
            card = card
                .child(ui::text(13., FontWeight::MEDIUM, ink::BODY).child(tr(label)))
                .child(field)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            button("admin-go", go, Kind::Primary, t)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.give(cx))),
                        )
                        .children(match &ask {
                            Ask::Code => Some(
                                ui::link("admin-new-phone", tr("Lost or changed telephone?"))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.door.new_phone();
                                        this.refused = None;
                                        cx.notify();
                                    })),
                            ),
                            Ask::NewPhone => Some(ui::link("admin-back", tr("Not now")).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.door.back();
                                    this.refused = None;
                                    cx.notify();
                                }),
                            )),
                            _ => None,
                        }),
                );
        }
        card = card.children(self.refused.as_ref().map(|why| {
            ui::text(13., FontWeight::NORMAL, ink::BODY)
                .text_color(ui::danger())
                .child(why.clone())
        }));
        div()
            .flex()
            .size_full()
            .items_center()
            .justify_center()
            .child(card)
            .into_any_element()
    }
}

/// The lines a launcher's answer holds.
fn lines(value: &serde_json::Value) -> Vec<String> {
    value["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line.as_str().map(str::to_string))
        .collect()
}

/// The key of the application as a picture to scan, baked for the screen's pixels.
fn admin_door_qr(
    secret: &[u8],
    account: &str,
    scale: f32,
) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let module = (4. * scale).max(4.).round() as u32;
    let image = horizon_launcher::admin_qr::picture(secret, account, module).ok()?;
    Some(std::sync::Arc::new(gpui::RenderImage::new([
        image::Frame::new(image),
    ])))
}
