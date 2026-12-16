//! The administration's three pages, once its door is open (`admin_window`): the servers of the
//! room, the students, the club; and the window's frame.
use super::*;
use crate::glass_ui::{self as ui, white};
use crate::scrollbar::TakeWheel;
use horizon_launcher::admin_door::Ask;
use horizon_launcher::agent::Order;
use horizon_launcher::club_state::State;
use horizon_theme::glass::ink;

impl Render for Admin {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        glass_ui::set_on(t.glass);
        glass_ui::set_light(!t.dark);
        glass_ui::set_hover_tint(None);
        glass::set_light(!t.dark);
        glass_ui::set_look(t.look);
        glass_ui::set_effects(horizon_launcher::effects::Effects::ALL);
        glass::set_look(t.look);
        // No scene behind the plates here: they are solid.
        glass::set_plain(true, None);
        self.scale = window.scale_factor();
        let content = if self.door.ask() == &Ask::Open {
            self.desk(&t, window, cx)
        } else {
            self.door_view(&t, window, cx)
        };
        div()
            .flex()
            .size_full()
            .bg(t.side)
            .font_family(horizon_theme::glass::FONT)
            .text_color(white(ink::FULL))
            .child(content)
    }
}

impl Admin {
    /// The window with its door open: a bar with the pages, then the page shown.
    fn desk(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let closed = self
            .club
            .as_ref()
            .is_ok_and(|state| state.locked || state.stopped);
        let here = self.people.len();
        let this = cx.entity().downgrade();
        let tabs = ui::segments(
            "admin-tabs",
            &[
                (Page::Servers, "Servers"),
                (Page::Students, "Students"),
                (Page::Club, "Club"),
            ],
            self.page,
            t,
            move |page, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.page = page;
                    this.note = None;
                    cx.notify();
                });
            },
        );
        let stop = if closed {
            button("admin-open-club", "Reopen the club", Kind::Primary, t).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.note = this.door.open_club().err();
                    this.club = this.door.club();
                    cx.notify();
                },
            ))
        } else {
            button("admin-stop-all", "Stop everything", Kind::Secondary, t).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.note = this.door.stop_everything().err();
                    this.club = this.door.club();
                    cx.notify();
                },
            ))
        };
        let bar = div()
            .flex()
            .items_center()
            .gap(px(20.))
            .px(px(28.))
            .h(px(76.))
            .flex_none()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        ui::text(13., FontWeight::MEDIUM, ink::NOTE)
                            .child(tr("The club's administration")),
                    )
                    .child(
                        ui::text(20., FontWeight::SEMIBOLD, ink::FULL).child(self.account.clone()),
                    ),
            )
            .child(div().flex_1())
            .child(tabs)
            .child(
                ui::text(13., FontWeight::NORMAL, ink::NOTE)
                    .child(trf("{count} open", &[("count", &here.to_string())])),
            )
            .child(stop);
        let page = match self.page {
            Page::Servers => self.servers_page(t, window, cx),
            Page::Students => self.students_page(t, window, cx),
            Page::Club => self.club_page(t, window, cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(bar)
            .children(self.master_note(t, cx))
            .child(div().flex_1().min_h_0().px(px(28.)).pb(px(16.)).child(page))
            .children(self.note.as_ref().map(|note| {
                ui::text(13., FontWeight::NORMAL, ink::BODY)
                    .px(px(28.))
                    .pb(px(12.))
                    .text_color(ui::danger())
                    .child(note.clone())
            }))
            .into_any_element()
    }

    // ----- Servers -------------------------------------------------------------------------------

    /// The computers where a launcher is open, and the servers of the one chosen: its console
    /// from afar.
    fn servers_page(
        &mut self,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut computers: Vec<String> = self
            .people
            .iter()
            .map(|person| person.computer.clone())
            .filter(|computer| !computer.is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for told in self.computers.keys().cloned().collect::<Vec<_>>() {
            if !computers.contains(&told) {
                computers.push(told);
            }
        }
        if self
            .picked
            .as_ref()
            .is_none_or(|picked| !computers.contains(picked))
        {
            self.picked = computers.first().cloned();
            self.chosen = None;
        }
        let picked = self.picked.clone();
        let mut left = div()
            .id("admin-computers")
            .flex()
            .flex_col()
            .gap(px(4.))
            .w(px(280.))
            .flex_none()
            .max_h_full()
            .overflow_y_scroll()
            .track_scroll(&self.computers_scroll.handle)
            .take_wheel(&self.computers_scroll);
        for computer in computers.iter().cloned() {
            let there: Vec<String> = self
                .people
                .iter()
                .filter(|person| person.computer == computer)
                .map(|person| person.name.clone())
                .collect();
            let current = picked.as_deref() == Some(computer.as_str());
            left = left.child(
                div()
                    .id(SharedString::from(format!("admin-computer-{computer}")))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p(px(10.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .when(current, |d| d.bg(white(0.1)))
                    .on_click(cx.listener({
                        let computer = computer.clone();
                        move |this, _: &ClickEvent, _, cx| {
                            this.picked = Some(computer.clone());
                            this.chosen = None;
                            cx.notify();
                        }
                    }))
                    .child(ui::text(14., FontWeight::MEDIUM, ink::FULL).child(computer.clone()))
                    .child(ui::text(12., FontWeight::NORMAL, ink::NOTE).child(there.join(", "))),
            );
        }
        if computers.is_empty() {
            left = left.child(ui::empty().child(tr("No launcher is open in the club yet.")));
        }
        let right = match &picked {
            Some(computer) => self.computer_pane(computer, t, window, cx),
            None => div().into_any_element(),
        };
        div()
            .flex()
            .gap(px(20.))
            .size_full()
            .child(left)
            .child(right)
            .into_any_element()
    }

    /// The servers of one computer, and the console of the one chosen.
    fn computer_pane(
        &mut self,
        computer: &str,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let told = self
            .computers
            .get(computer)
            .map(|told| told.servers.clone());
        let log: Vec<String> = self
            .computers
            .get(computer)
            .map(|told| told.log.clone())
            .unwrap_or_default();
        let servers =
            told.unwrap_or_else(|| Err(tr("Waiting for this computer's launcher…").to_string()));
        if self.chosen.as_ref().is_some_and(|chosen| {
            !servers
                .as_ref()
                .is_ok_and(|list| list.iter().any(|s| &s.name == chosen))
        }) {
            self.chosen = None;
        }
        let chosen = self.chosen.clone();
        let mut pane = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(ui::card_heading(computer.to_string()))
            .child(ui::card_note(tr(
                "Its servers, as its launcher tells of them. The console takes the commands of \
                 the game.",
            )));
        match &servers {
            Err(why) => {
                pane = pane.child(ui::text(13., FontWeight::NORMAL, ink::NOTE).child(why.clone()))
            }
            Ok(list) if list.is_empty() => {
                pane = pane.child(ui::empty().child(tr("This computer hosts no server.")))
            }
            Ok(list) => {
                let mut rows = div().flex().flex_col().gap(px(6.)).flex_none();
                for server in list {
                    let on = chosen.as_deref() == Some(server.name.as_str());
                    let said = if server.running {
                        trf(
                            "{count} online",
                            &[("count", &server.players.len().to_string())],
                        )
                    } else {
                        tr("Stopped").to_string()
                    };
                    rows = rows.child(
                        ui::card(
                            SharedString::from(format!("admin-server-{}", server.name)),
                            12.,
                            t,
                        )
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(14.))
                        .py(px(10.))
                        .when(on, |d| d.bg(white(0.1)))
                        .on_click(cx.listener({
                            let name = server.name.clone();
                            move |this, _: &ClickEvent, _, cx| {
                                this.chosen = Some(name.clone());
                                cx.notify();
                            }
                        }))
                        .child(ui::dot(if server.running {
                            ui::Tone::Live
                        } else {
                            ui::Tone::Off
                        }))
                        .child(
                            ui::text(14., FontWeight::MEDIUM, ink::FULL).child(server.name.clone()),
                        )
                        .child(ui::text(13., FontWeight::NORMAL, ink::NOTE).child(said))
                        .child(div().flex_1())
                        .child(
                            ui::text(12., FontWeight::NORMAL, ink::QUIET)
                                .child(server.players.join(", ")),
                        ),
                    );
                }
                pane = pane.child(rows);
            }
        }

        let Some(server) = chosen else {
            return pane.into_any_element();
        };
        let computer = computer.to_string();
        let (shown, name) = (computer.clone(), server.clone());
        let mut buttons = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_none()
            .flex_wrap();
        buttons = buttons
            .child(
                button("admin-console", "Show the console", Kind::Secondary, t).on_click(
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.send(
                            std::slice::from_ref(&shown),
                            &Order::Log {
                                server: name.clone(),
                                lines: 200,
                            },
                        );
                        window.focus(&this.command_focus, cx);
                        cx.notify();
                    }),
                ),
            )
            .child(
                button("admin-stop", "Stop", Kind::Secondary, t).on_click(cx.listener({
                    let (computer, server) = (computer.clone(), server.clone());
                    move |this, _: &ClickEvent, _, cx| {
                        this.send(
                            std::slice::from_ref(&computer),
                            &Order::Stop {
                                server: server.clone(),
                            },
                        );
                        this.note = None;
                        cx.notify();
                    }
                })),
            )
            .child(
                button("admin-restart", "Restart", Kind::Secondary, t).on_click(cx.listener({
                    let (computer, server) = (computer.clone(), server.clone());
                    move |this, _: &ClickEvent, _, cx| {
                        this.send(
                            std::slice::from_ref(&computer),
                            &Order::Restart {
                                server: server.clone(),
                            },
                        );
                        this.note = None;
                        cx.notify();
                    }
                })),
            )
            .child(
                button("admin-operator", "Make me an operator", Kind::Secondary, t).on_click(
                    cx.listener({
                        let (computer, server) = (computer.clone(), server.clone());
                        move |this, _: &ClickEvent, _, cx| {
                            let shared = horizon_launcher::config::Config::load()
                                .map(|config| config.club.shared_accounts)
                                .unwrap_or_default();
                            match horizon_launcher::identity::player(&shared) {
                                Ok(player) => {
                                    this.send(
                                        std::slice::from_ref(&computer),
                                        &Order::Operator {
                                            server: server.clone(),
                                            player,
                                        },
                                    );
                                    this.note = None;
                                }
                                Err(why) => this.note = Some(why.to_string()),
                            }
                            cx.notify();
                        }
                    }),
                ),
            );
        pane = pane.child(buttons);

        // The console: what was said, then a command line.
        let focused = self.command_focus.is_focused(window);
        let lines = div()
            .id("admin-log")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.log_scroll.handle)
            .take_wheel(&self.log_scroll)
            .p(px(12.))
            .rounded(px(12.))
            .bg(white(0.04))
            .font_family(theme::MONO)
            .text_size(px(12.))
            .line_height(px(19.))
            .text_color(white(0.75))
            .children(log.into_iter().map(|line| div().child(line)));
        let command = ui::field(focused, false)
            .id("admin-command")
            .track_focus(&self.command_focus)
            .cursor_text()
            .flex_1()
            .child(div().flex_1().min_w_0().child(line_edit::content(
                &self.command,
                t,
                focused,
                false,
                false,
                "A command, as in the game",
            )))
            .on_key_down(cx.listener({
                let (computer, server) = (computer.clone(), server.clone());
                move |this, ev: &KeyDownEvent, _, cx| {
                    match line_edit::handle(&mut this.command, ev, cx) {
                        Key::Enter if !this.command.text().trim().is_empty() => {
                            let line = this.command.take();
                            this.said(&computer, format!("> {line}"));
                            let order = Order::Console {
                                server: server.clone(),
                                line,
                            };
                            this.send(std::slice::from_ref(&computer), &order);
                            cx.notify();
                        }
                        Key::Pass => {}
                        _ => cx.notify(),
                    }
                    cx.stop_propagation();
                }
            }));
        let command = line_edit::mouse(command, cx, |this| &mut this.command);
        pane = pane.child(lines).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .flex_none()
                .child(command)
                .child(
                    button("admin-run", "Run", Kind::Primary, t).on_click(cx.listener({
                        let (computer, server) = (computer.clone(), server.clone());
                        move |this, _: &ClickEvent, _, cx| {
                            if this.command.text().trim().is_empty() {
                                return;
                            }
                            let line = this.command.take();
                            this.said(&computer, format!("> {line}"));
                            let order = Order::Console {
                                server: server.clone(),
                                line,
                            };
                            this.send(std::slice::from_ref(&computer), &order);
                            cx.notify();
                        }
                    })),
                ),
        );
        pane.into_any_element()
    }

    // ----- Students ------------------------------------------------------------------------------

    /// Who came to the club: who is there now, who came before; a student chosen is kept out of
    /// the club, taken back, or made to play under a name.
    fn students_page(
        &mut self,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state: State = self.club.clone().unwrap_or_default();
        let excluded: Vec<String> = state.excluded.clone();
        let names = state.names.clone();
        struct Seen {
            id: Option<String>,
            name: String,
            computer: String,
            there: bool,
        }
        let mut seen: Vec<Seen> = Vec::new();
        for person in &self.people {
            seen.push(Seen {
                id: (!person.id.is_empty()).then(|| person.id.clone()),
                name: person.name.clone(),
                computer: person.computer.clone(),
                there: true,
            });
        }
        for (id, known) in &self.known {
            if !seen
                .iter()
                .any(|one| one.id.as_deref() == Some(id.as_str()))
            {
                seen.push(Seen {
                    id: Some(id.clone()),
                    name: known.name.clone(),
                    computer: known.computer.clone(),
                    there: false,
                });
            }
        }
        for id in &excluded {
            if !seen
                .iter()
                .any(|one| one.id.as_deref() == Some(id.as_str()))
            {
                seen.push(Seen {
                    id: Some(id.clone()),
                    name: tr("A session nobody saw since").to_string(),
                    computer: String::new(),
                    there: false,
                });
            }
        }
        if self.student.as_ref().is_some_and(|picked| {
            !seen
                .iter()
                .any(|one| one.id.as_deref() == Some(picked.as_str()))
        }) {
            self.student = None;
        }
        let picked = self.student.clone();
        let mut list = div()
            .id("admin-students")
            .flex()
            .flex_col()
            .gap(px(4.))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.students_scroll.handle)
            .take_wheel(&self.students_scroll);
        for one in seen.iter().filter(|one| one.id.is_some()) {
            let id = one.id.clone().unwrap_or_default();
            let out = excluded.contains(&id);
            let named = names.get(&id).cloned();
            let current = picked.as_deref() == Some(id.as_str());
            let detail = [
                one.computer.clone(),
                if one.there {
                    tr("here now").to_string()
                } else {
                    String::new()
                },
                if out {
                    tr("kept out of the club").to_string()
                } else {
                    String::new()
                },
                named
                    .map(|name| trf("plays under {name}", &[("name", &name)]))
                    .unwrap_or_default(),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            list = list.child(
                div()
                    .id(SharedString::from(format!("admin-student-{id}")))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(10.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .when(current, |d| d.bg(white(0.1)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.student = Some(id.clone());
                        this.name.set(
                            this.club
                                .as_ref()
                                .ok()
                                .and_then(|state| state.imposes(&id))
                                .unwrap_or_default()
                                .to_string(),
                        );
                        cx.notify();
                    }))
                    .child(ui::dot(match (one.there, out) {
                        (false, _) => ui::Tone::Off,
                        (_, true) => ui::Tone::Warn,
                        (true, false) => ui::Tone::Live,
                    }))
                    .child(ui::text(14., FontWeight::MEDIUM, ink::FULL).child(one.name.clone()))
                    .child(
                        ui::text(12., FontWeight::NORMAL, ink::NOTE)
                            .min_w_0()
                            .truncate()
                            .child(detail),
                    ),
            );
        }
        if self.people.is_empty() && self.known.is_empty() && excluded.is_empty() {
            list = list.child(ui::empty().child(tr("Nobody came with this launcher version yet.")));
        }

        let mut act = div().flex().flex_col().gap(px(10.)).flex_none();
        if let Some(id) = picked {
            let out = excluded.contains(&id);
            let (focused, field) = (self.name_focus.is_focused(window), &self.name);
            let name_field = ui::field(focused, false)
                .id("admin-name")
                .track_focus(&self.name_focus)
                .cursor_text()
                .w(px(180.))
                .child(div().flex_1().min_w_0().child(line_edit::content(
                    field, t, focused, false, false, "A name",
                )))
                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                    match line_edit::handle(&mut this.name, ev, cx) {
                        Key::Enter => this.impose(cx),
                        Key::Pass => return,
                        _ => {}
                    }
                    cx.stop_propagation();
                    cx.notify();
                }));
            let name_field = line_edit::mouse(name_field, cx, |this| &mut this.name);
            act = act.child(ui::card_heading(tr("The student chosen"))).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        if out {
                            button(
                                "admin-take-back",
                                "Take back into the club",
                                Kind::Primary,
                                t,
                            )
                        } else {
                            button("admin-keep-out", "Keep out of the club", Kind::Secondary, t)
                        }
                        .on_click(cx.listener({
                            let id = id.clone();
                            move |this, _: &ClickEvent, _, cx| {
                                this.note = if out {
                                    this.door.take_back(&id)
                                } else {
                                    this.door.keep_out(&id)
                                }
                                .err();
                                this.club = this.door.club();
                                cx.notify();
                            }
                        })),
                    )
                    .child(name_field)
                    .child(
                        button(
                            "admin-impose",
                            "Make them play under this name",
                            Kind::Secondary,
                            t,
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.impose(cx))),
                    )
                    .child(if names.contains_key(&id) {
                        button("admin-free", "Their login's name again", Kind::Ghost, t)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.note = this.door.free(&id).err();
                                this.club = this.door.club();
                                cx.notify();
                            }))
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    }),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .size_full()
            .child(ui::card_note(tr(
                "A student kept out of the club plays on no computer of it until they are taken \
                 back. A name given is the one their launcher takes, whatever the session says.",
            )))
            .child(list)
            .child(act)
            .into_any_element()
    }

    fn impose(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.student.clone() else {
            return;
        };
        let name = self.name.text().trim().to_string();
        self.note = self.door.impose(&id, &name).err();
        self.club = self.door.club();
        cx.notify();
    }

    // ----- Club ----------------------------------------------------------------------------------

    fn club_page(&mut self, t: &Theme, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (locked, stopped, here) = (
            self.club.as_ref().is_ok_and(|state| state.locked),
            self.club.as_ref().is_ok_and(|state| state.stopped),
            self.people.len(),
        );
        let said = if locked {
            tr("The club is locked: three codes were missed.")
        } else if stopped {
            tr("The club is stopped by the supervisor.")
        } else {
            tr("The club is open.")
        };
        let card = |id: &'static str| {
            ui::card(id, 16., t)
                .flex()
                .flex_col()
                .gap(px(10.))
                .p(px(18.))
                .cursor_default()
        };
        let builds = horizon_launcher::backend::installed();
        div()
            .id("admin-club")
            .flex()
            .flex_col()
            .gap(px(14.))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.club_scroll.handle)
            .take_wheel(&self.club_scroll)
            .child(ui::card_heading(tr("The club")))
            .child(
                card("admin-club-state")
                    .child(ui::text(15., FontWeight::MEDIUM, ink::FULL).child(said.to_string()))
                    .child(ui::card_note(trf(
                        "{count} launchers open now. « Stop everything » closes the club to every \
                         student and stops the servers they host; the code of the application \
                         opens it again.",
                        &[("count", &here.to_string())],
                    )))
                    .child(div().flex().gap(px(8.)).child(if stopped || locked {
                        button("admin-reopen", "Reopen the club", Kind::Primary, t).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.note = this.door.open_club().err();
                                this.club = this.door.club();
                                cx.notify();
                            }),
                        )
                    } else {
                        button("admin-stop", "Stop everything", Kind::Secondary, t).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.note = this.door.stop_everything().err();
                                this.club = this.door.club();
                                cx.notify();
                            }),
                        )
                    })),
            )
            .child(
                card("admin-club-phone")
                    .child(ui::card_heading(tr("The application of codes")))
                    .child(ui::card_note(tr(
                        "For a new telephone: the master code is asked for, and a new picture to \
                         scan is shown.",
                    )))
                    .child(
                        button(
                            "admin-new-phone",
                            "Set the application up again",
                            Kind::Secondary,
                            t,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.door.new_phone();
                                this.refused = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                card("admin-club-folder")
                    .child(ui::card_heading(tr("The club's folder")))
                    .child(ui::card_note(self.door.root().display().to_string()))
                    .child(ui::card_note(trf(
                        "Launcher {version}; {count} builds of the game installed.",
                        &[
                            ("version", horizon_launcher::backend::VERSION),
                            ("count", &builds.len().to_string()),
                        ],
                    ))),
            )
            .into_any_element()
    }
}
