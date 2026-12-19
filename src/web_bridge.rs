use crate::{MainWindow, Model};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Ready,
    Entry {
        role: i32,
    },
    Navigate {
        page: i32,
    },
    Login {
        client: String,
        #[serde(default)]
        packs: u32,
    },
    CmdDemo {
        enabled: bool,
    },
    CmdStage {
        command: String,
        input: crate::commands::Input,
    },
    CmdCommit {
        ticket: u32,
    },
    CmdCancel,
    CmdDisconnect,
    CmdHelp {
        panel: bool,
    },
    Logout,
    Activate,
    Cancel,
    ListChannels,
    ChooseChannel {
        id: String,
    },
    Chat,
    Demo,
    Roster,
    SelectPerson {
        id: String,
    },
    SelectMessage {
        id: String,
    },
    ClearSelection,
    Manual {
        enabled: bool,
    },
    Save {
        repeat: bool,
        domains: String,
    },
    ClearLog,
    RefreshBans,
    Lookup {
        login: String,
    },
    Dismiss {
        id: String,
    },
    Stage {
        kind: String,
        code: i32,
        id: String,
    },
    Confirm {
        ticket: u32,
    },
    Unstage,
}

#[derive(Clone, PartialEq, Eq)]
enum Kind {
    Panel(i32, String, String, bool),
    Demo(String, String),
    Ban(String),
    Exact(String),
    Review(i32, String),
}
struct Intent {
    ticket: u32,
    page: i32,
    channel: String,
    actor: String,
    target: String,
    label: &'static str,
    kind: Kind,
    start: std::time::Instant,
}
#[derive(Default)]
pub struct Bridge {
    next: u32,
    demo: bool,
    intent: Option<Intent>,
    engine: Option<crate::commands::Engine>,
}

fn clear(w: &MainWindow) {
    w.set_selected_user("".into());
    w.set_selected_name("".into());
    w.set_selected_message("".into());
    w.set_selected_text("".into());
    w.set_selected_punished(false);
}
fn online(w: &MainWindow) -> bool {
    w.get_chat_active() && w.get_chat_state() == "Online"
}
fn protected(w: &MainWindow) -> bool {
    w.get_chat_lines()
        .iter()
        .any(|r| r.user_id == w.get_selected_user() && r.protected)
        || w.get_selected_name() == w.get_target_login()
        || w.get_selected_name() == w.get_streamer_account()
}
impl Bridge {
    pub fn with_engine(engine: crate::commands::Engine) -> Self {
        Self {
            engine: Some(engine),
            ..Default::default()
        }
    }

    fn current(&self, w: &MainWindow, i: &Intent) -> bool {
        if let Kind::Demo(user, message) = &i.kind {
            return self.demo
                && !w.get_busy()
                && !w.get_chat_active()
                && w.get_page() == 2
                && i.start.elapsed().as_secs() < 30
                && *user == w.get_selected_user().as_str()
                && *message == w.get_selected_message().as_str();
        }
        if i.start.elapsed().as_secs() >= 30
            || w.get_busy()
            || !w.get_streamer_ready()
            || !w.get_manual_actions()
            || self.demo
            || i.page != w.get_page()
            || i.channel != w.get_target_login().as_str()
            || i.actor != w.get_streamer_account().as_str()
        {
            return false;
        }
        match &i.kind {
            Kind::Demo(..) => false,
            Kind::Panel(_, u, m, p) => {
                online(w)
                    && !protected(w)
                    && *u == w.get_selected_user().as_str()
                    && *m == w.get_selected_message().as_str()
                    && *p == w.get_selected_punished()
            }
            Kind::Ban(u) => {
                w.get_target_own() && w.get_banned().iter().any(|row| row.user_id == u.as_str())
            }
            Kind::Exact(u) => !u.is_empty() && *u == w.get_unban_resolved().as_str(),
            Kind::Review(_, id) => {
                online(w) && w.get_review_ready() && *id == w.get_review_id().as_str()
            }
        }
    }
    pub fn handle(&mut self, w: &MainWindow, raw: &str) -> bool {
        if raw.len() > 8192 {
            return false;
        }
        let Ok(c) = serde_json::from_str::<Command>(raw) else {
            return false;
        };
        let page = w.get_page();
        let idle = !w.get_busy() && !w.get_chat_active();
        if !matches!(c, Command::Ready | Command::Confirm { .. }) {
            self.intent = None;
        }
        if let Some(engine) = &mut self.engine {
            if !matches!(c, Command::Ready | Command::CmdCommit { .. }) {
                engine.invalidate_intent();
            }
        }
        match c {
            Command::Ready => {}
            Command::CmdDemo { enabled } if page == 7 => {
                if let Some(engine) = &mut self.engine {
                    engine.set_demo(w, enabled);
                }
            }
            Command::CmdStage { command, input } if page == 7 => {
                if let Some(engine) = &mut self.engine {
                    engine.stage(w, &command, input);
                }
            }
            Command::CmdCommit { ticket } if page == 7 => {
                if let Some(engine) = &mut self.engine {
                    engine.confirm(w, ticket);
                }
            }
            Command::CmdCancel if page == 7 => {}
            Command::CmdDisconnect
                if page == 7 && !w.get_action_pending() && w.get_chat_active() =>
            {
                w.invoke_stop_chat()
            }
            Command::CmdHelp { panel } if page == 7 && !w.get_action_pending() => {
                let url = if panel {
                    if let Some(login) = crate::session::normalize_login(&w.get_target_login()) {
                        format!("https://www.twitch.tv/moderator/{login}")
                    } else {
                        "https://www.twitch.tv/moderator".to_string()
                    }
                } else {
                    "https://help.twitch.tv/s/article/chat-commands?language=pt_BR".to_string()
                };
                if webbrowser::open(&url).is_err() {
                    w.set_status("Não foi possível abrir a página oficial da Twitch.".into());
                }
            }

            Command::Entry { role } if page == 0 && idle => {
                self.demo = false;
                w.invoke_choose_entry(role);
            }
            Command::Navigate { page: next }
                if !w.get_busy()
                    && ((next == 0 && idle)
                        || (matches!(next, 1 | 2 | 3 | 7) && page != 0)
                        || (next == 4 && page != 0 && w.get_target_own())
                        || (next == 6
                            && page != 0
                            && !w.get_target_login().is_empty()
                            && !w.get_target_own())) =>
            {
                w.set_page(next);
                if page != next && (page == 7 || next == 7) {
                    if let Some(engine) = &mut self.engine {
                        engine.page_changed(w);
                    }
                }
                if next == 0 {
                    self.demo = false;
                    clear(w);
                    w.set_chat_lines(Default::default());
                    w.set_chatters(Default::default());
                }
            }
            Command::Login { client, packs } if page == 1 && idle && client.len() <= 128 => {
                w.set_command_packs((packs & 15) as i32);
                w.set_client_id(client.into());
                w.invoke_login_twitch();
            }
            Command::Logout if page == 1 && idle => {
                self.demo = false;
                w.invoke_logout_twitch();
                w.set_page(0);
            }
            Command::Activate if page == 1 => w.invoke_open_activation(),
            Command::Cancel if !w.get_action_pending() => w.invoke_cancel(),
            Command::ListChannels if page == 5 => w.invoke_list_channels(),
            Command::ChooseChannel { id } if page == 5 && !id.is_empty() => {
                w.invoke_choose_session(id.into())
            }
            Command::Chat if page == 2 && !w.get_action_pending() => {
                if w.get_chat_active() {
                    w.invoke_stop_chat();
                } else if w.get_streamer_ready() && !w.get_target_login().is_empty() && idle {
                    self.demo = false;
                    w.invoke_start_chat();
                } else if idle {
                    w.set_page(0);
                    self.demo = false;
                }
            }
            Command::Demo if page == 2 && idle => {
                self.demo = true;
                clear(w);
                w.invoke_demo_panel();
                demo_messages(w);
            }
            Command::Roster if page == 2 && online(w) && !w.get_busy() => {
                clear(w);
                w.invoke_refresh_roster(false);
            }
            Command::SelectPerson { id } if page == 2 && !w.get_busy() => {
                if let Some(p) = w.get_chatters().iter().find(|p| p.user_id == id.as_str()) {
                    clear(w);
                    w.set_selected_user(p.user_id);
                    w.set_selected_name(p.name);
                    w.set_selected_punished(w.get_roster_mode());
                }
            }
            Command::SelectMessage { id } if page == 2 && !w.get_busy() && !id.is_empty() => {
                if let Some(p) = w
                    .get_chat_lines()
                    .iter()
                    .find(|p| p.message_id == id.as_str())
                {
                    clear(w);
                    w.set_selected_user(p.user_id);
                    w.set_selected_name(p.name);
                    w.set_selected_message(p.message_id);
                    w.set_selected_text(p.body);
                }
            }
            Command::ClearSelection if page == 2 && !w.get_busy() => clear(w),
            Command::Manual { enabled }
                if page == 1
                    && idle
                    && w.get_streamer_ready()
                    && !w.get_target_login().is_empty() =>
            {
                w.set_manual_actions(enabled)
            }
            Command::Save { repeat, domains } if page == 1 && idle && domains.len() <= 4096 => {
                w.set_repeat_rule(repeat);
                w.set_blocked_domains(domains.into());
                w.invoke_save_settings();
            }
            Command::ClearLog if page == 3 && !w.get_busy() => w.invoke_clear_log(),
            Command::RefreshBans if page == 4 && w.get_target_own() => w.invoke_refresh_bans(),
            Command::Lookup { login } if page == 6 && login.len() <= 64 => {
                w.set_unban_login(login.into());
                w.invoke_lookup_unban();
            }
            Command::Dismiss { id }
                if page == 3 && !w.get_busy() && id == w.get_review_id().as_str() =>
            {
                w.invoke_dismiss_review()
            }
            Command::Stage { kind, code, id } => {
                self.stage(w, &kind, code, &id);
            }
            Command::Confirm { ticket } => {
                if let Some(i) = self
                    .intent
                    .take()
                    .filter(|i| i.ticket == ticket && self.current(w, i))
                {
                    match i.kind {
                        Kind::Demo(..) => {
                            w.set_status(
                                format!(
                                    "Simulação: {} para {}. Nada foi enviado à Twitch.",
                                    i.label, i.target
                                )
                                .into(),
                            );
                            clear(w);
                        }
                        Kind::Panel(code, ..) => w.invoke_panel_action(code),
                        Kind::Ban(id) => {
                            if let Some(row) =
                                w.get_banned().iter().find(|r| r.user_id == id.as_str())
                            {
                                w.set_ban_pick(row);
                                w.invoke_remove_ban(id.into());
                            }
                        }
                        Kind::Exact(_) => w.invoke_confirm_unban(),
                        Kind::Review(code, _) => w.invoke_apply_review(code == 2),
                    }
                }
            }
            Command::Unstage => {}
            _ => return false,
        }
        true
    }
    fn stage(&mut self, w: &MainWindow, kind: &str, code: i32, id: &str) {
        let (kind, label, target) = match (w.get_page(), kind, code) {
            (2, "panel", code @ 1..=5)
                if !w.get_selected_user().is_empty()
                    && (code != 5 || !w.get_selected_message().is_empty())
                    && (code == 4) == w.get_selected_punished() =>
            {
                (
                    Kind::Panel(
                        code,
                        w.get_selected_user().to_string(),
                        w.get_selected_message().to_string(),
                        w.get_selected_punished(),
                    ),
                    [
                        "",
                        "Aplicar timeout de 1 min",
                        "Aplicar timeout de 10 min",
                        "Banir",
                        "Remover punição",
                        "Excluir mensagem",
                    ][code as usize],
                    format!("@{}", w.get_selected_name()),
                )
            }
            (4, "ban", 0) => match w.get_banned().iter().find(|r| r.user_id == id) {
                Some(r) => (
                    Kind::Ban(id.into()),
                    "Remover punição",
                    format!("@{}", r.name),
                ),
                None => return,
            },
            (6, "exact", 0) if w.get_unban_resolved() == id => {
                (Kind::Exact(id.into()), "Remover punição", id.into())
            }
            (3, "review", code @ 1..=2) if !id.is_empty() && w.get_review_id() == id => (
                Kind::Review(code, id.into()),
                if code == 2 {
                    "Aplicar timeout de 1 min"
                } else {
                    "Excluir mensagem"
                },
                w.get_review_text().to_string(),
            ),
            _ => return,
        };
        self.next = self.next.wrapping_add(1);
        let (kind, channel) = match kind {
            Kind::Panel(_, user, message, _) if self.demo => {
                (Kind::Demo(user, message), "canal_exemplo".into())
            }
            kind => (kind, w.get_target_login().to_string()),
        };
        let i = Intent {
            ticket: self.next,
            page: w.get_page(),
            channel,
            actor: w.get_streamer_account().to_string(),
            target,
            label,
            kind,
            start: std::time::Instant::now(),
        };
        if !i.channel.is_empty() && self.current(w, &i) {
            self.intent = Some(i);
        }
    }
    pub fn snapshot(&mut self, w: &MainWindow) -> Value {
        if self.intent.as_ref().is_some_and(|i| !self.current(w, i)) {
            self.intent = None;
        }
        let people = |m: slint::ModelRc<crate::PersonRow>| {
            m.iter()
                .map(|r| json!({"id":r.user_id.as_str(),"name":r.name.as_str()}))
                .collect::<Vec<_>>()
        };
        let chat = w.get_chat_lines().iter().map(|r| json!({"id":r.message_id.as_str(),"user":r.user_id.as_str(),"name":r.name.as_str(),"body":r.body.as_str()})).collect::<Vec<_>>();
        let bans = w.get_banned().iter().map(|r| json!({"id":r.user_id.as_str(),"name":r.name.as_str(),"reason":r.reason.as_str(),"kind":r.kind.as_str(),"expiry":r.expiry.as_str(),"moderator":r.moderator.as_str()})).collect::<Vec<_>>();
        let commands = if w.get_page() == 7 {
            self.engine.as_mut().map(|e| e.snapshot(w))
        } else {
            None
        };
        json!({
            "commands":commands,
            "page":w.get_page(),"role":w.get_entry_role(),"account":w.get_streamer_account().as_str(),
            "connected":w.get_streamer_ready(),"channel":w.get_target_login().as_str(),"own":w.get_target_own(),
            "code":w.get_auth_code().as_str(),"busy":w.get_busy(),"pending":w.get_action_pending(),
            "status":w.get_status().as_str(),"active":w.get_chat_active(),"chatState":w.get_chat_state().as_str(),
            "manual":w.get_manual_actions(),"domains":w.get_blocked_domains().as_str(),"repeat":w.get_repeat_rule(),
            "review":w.get_review_ready(),"reviewId":w.get_review_id().as_str(),"reviewCount":w.get_review_count(),
            "reviewText":w.get_review_text().as_str(),"activity":w.get_activity().as_str(),
            "people":people(w.get_chatters()),"channels":people(w.get_channel_rows()),"channelStatus":w.get_channel_status().as_str(),
            "bans":bans,"bansStatus":w.get_bans_status().as_str(),"chat":chat,"rosterStatus":w.get_roster_status().as_str(),
            "selected":w.get_selected_user().as_str(),"selectedName":w.get_selected_name().as_str(),
            "message":w.get_selected_message().as_str(),"messageText":w.get_selected_text().as_str(),"punished":w.get_selected_punished(),
            "protected":protected(w),"resolved":w.get_unban_resolved().as_str(),"demo":self.demo,
            "intent":self.intent.as_ref().map(|i|json!({"ticket":i.ticket,"target":i.target,"channel":i.channel,"label":i.label}))
        })
    }
}

fn demo_messages(w: &MainWindow) {
    let demo = [
        (
            "1",
            "ana_exemplo",
            "Boa noite! Hoje vai ter gameplay até mais tarde?",
        ),
        ("2", "leo_exemplo", "Cheguei agora. Qual é o jogo de hoje?"),
        ("3", "nina_exemplo", "O áudio está ótimo por aqui."),
        ("4", "cafe_exemplo", "Tô torcendo pela próxima partida ☕"),
        ("5", "gui_exemplo", "Valeu pela dica da configuração!"),
        ("2", "leo_exemplo", "Agora vi o nome do jogo. Obrigado!"),
    ];
    let people = demo[..5]
        .iter()
        .map(|(id, name, _)| crate::PersonRow {
            user_id: (*id).into(),
            name: (*name).into(),
        })
        .collect::<Vec<_>>();
    w.set_chatters(slint::ModelRc::from(people.as_slice()));
    w.set_chat_lines(Default::default());
    for (i, (id, name, body)) in demo.iter().enumerate() {
        crate::chat_line_event(w, name, body, id, &format!("demo-msg-{i}"), false);
    }
}

#[test]
fn web_session_and_demo_do_not_dispatch_real_actions() {
    use slint::platform::{
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        Platform, WindowAdapter,
    };
    use std::{cell::Cell, rc::Rc};
    struct Headless;
    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }
    }
    slint::platform::set_platform(Box::new(Headless)).unwrap();
    let app = crate::init().unwrap();
    let w = &app.w;
    let mut b = Bridge::default();
    let writes = Rc::new(Cell::new(0));
    let count = writes.clone();
    w.on_panel_action(move |_| count.set(count.get() + 1));
    assert_eq!(b.snapshot(w)["page"], 0);
    assert!(b.handle(w, r#"{"op":"entry","role":2}"#));
    assert_eq!(b.snapshot(w)["page"], 1);
    assert_eq!(b.snapshot(w)["role"], 2);
    assert!(b.handle(w, r#"{"op":"navigate","page":0}"#));
    assert!(b.handle(w, r#"{"op":"entry","role":1}"#));
    assert_eq!(b.snapshot(w)["role"], 1);
    assert!(b.handle(w, r#"{"op":"navigate","page":2}"#));
    assert!(b.handle(w, r#"{"op":"demo"}"#));
    assert_eq!(b.snapshot(w)["demo"], true);
    assert_eq!(b.snapshot(w)["chat"].as_array().unwrap().len(), 6);
    b.handle(w, r#"{"op":"select_person","id":"1"}"#);
    b.handle(w, r#"{"op":"stage","kind":"panel","code":5,"id":""}"#);
    assert_eq!(b.snapshot(w)["intent"], Value::Null);
    b.handle(w, r#"{"op":"select_message","id":"demo-msg-0"}"#);
    b.handle(w, r#"{"op":"stage","kind":"panel","code":5,"id":""}"#);
    let intent = b.snapshot(w)["intent"].clone();
    assert_eq!(intent["target"], "@ana_exemplo");
    b.handle(w, r#"{"op":"select_person","id":"2"}"#);
    b.handle(
        w,
        &json!({"op":"confirm","ticket":intent["ticket"]}).to_string(),
    );
    assert!(!w.get_status().contains("Simulação"));
    b.handle(w, r#"{"op":"stage","kind":"panel","code":3,"id":""}"#);
    let ticket = b.snapshot(w)["intent"]["ticket"].clone();
    b.handle(w, &json!({"op":"confirm","ticket":ticket}).to_string());
    assert!(w.get_status().contains("Simulação"));
    assert_eq!(writes.get(), 0);
    assert!(!b.handle(w, r#"{"op":"entry","role":1,"extra":"ignored?"}"#));
}
