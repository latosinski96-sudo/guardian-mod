//! Human-operated Twitch moderation panel. Rules do not execute actions.
use super::*;

const CHATTERS: &str = "https://api.twitch.tv/helix/chat/chatters";
const BANS: &str = "https://api.twitch.tv/helix/moderation/bans";
const BANNED: &str = "https://api.twitch.tv/helix/moderation/banned";
const CHAT: &str = "https://api.twitch.tv/helix/moderation/chat";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Timeout(u32),
    Ban,
    Unban,
    Delete,
}
impl Action {
    fn from_code(code: i32) -> Option<Self> {
        match code {
            1 => Some(Self::Timeout(60)),
            2 => Some(Self::Timeout(600)),
            3 => Some(Self::Ban),
            4 => Some(Self::Unban),
            5 => Some(Self::Delete),
            _ => None,
        }
    }
    fn label(&self) -> &'static str {
        match self {
            Self::Timeout(60) => "Timeout de 1 min",
            Self::Timeout(_) => "Timeout de 10 min",
            Self::Ban => "Banimento permanente",
            Self::Unban => "Remover punição",
            Self::Delete => "Excluir mensagem selecionada",
        }
    }
}
fn allowed(
    action: &Action,
    punished: bool,
    punished_view: bool,
    listed: bool,
    exact_message: bool,
) -> bool {
    match action {
        Action::Unban => punished && punished_view && listed,
        Action::Delete => !punished && exact_message,
        _ => !punished && (exact_message || (!punished_view && listed)),
    }
}
fn user_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id.bytes().all(|c| c.is_ascii_digit())
}
fn message_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}
fn sanction_payload(id: &str, a: &Action) -> Result<Value> {
    if !user_id(id) {
        bail!("Conta inválida");
    }
    let mut payload = json!({"data":{"user_id":id, "reason":"Ação manual no Guardian Mod"}});
    match a {
        Action::Timeout(n) => payload["data"]["duration"] = json!(n),
        Action::Ban => {}
        _ => bail!("Ação incompatível"),
    }
    Ok(payload)
}

#[derive(Debug, PartialEq, Eq)]
struct RosterEntry {
    id: String,
    login: String,
    reason: String,
    expiry: String,
    moderator: String,
}

impl RosterEntry {
    fn read(v: &Value) -> Option<Self> {
        let id = field(v, "user_id").ok()?;
        let login = field(v, "user_login").ok()?.trim();
        if !user_id(id) || login.is_empty() {
            return None;
        }
        let clean = |key| {
            v[key]
                .as_str()
                .unwrap_or("")
                .chars()
                .filter(|c| !c.is_control() || c.is_whitespace())
                .take(500)
                .collect::<String>()
                .trim()
                .to_string()
        };
        Some(Self {
            id: id.to_owned(),
            login: login.to_owned(),
            reason: clean("reason"),
            expiry: clean("expires_at"),
            moderator: clean("moderator_login"),
        })
    }

    fn ban_row(self) -> BanRow {
        let timeout = !self.expiry.is_empty();
        BanRow {
            user_id: self.id.into(),
            name: self.login.into(),
            reason: if self.reason.is_empty() {
                "Motivo não informado pela Twitch".into()
            } else {
                self.reason.into()
            },
            kind: if timeout {
                "Timeout ativo".into()
            } else {
                "Banimento permanente".into()
            },
            expiry: if timeout {
                self.expiry.replace('T', " ").replace('Z', " UTC").into()
            } else {
                "Sem expiração".into()
            },
            moderator: if self.moderator.is_empty() {
                "Não informado".into()
            } else {
                format!("@{}", self.moderator).into()
            },
        }
    }
}

async fn roster(
    http: &Client,
    account: &Twitch,
    channel: &Channel,
    punished: bool,
    stop: &AtomicBool,
) -> Result<(Vec<RosterEntry>, bool)> {
    let mut cursor = String::new();
    let mut people = std::collections::BTreeMap::<String, RosterEntry>::new();
    let mut more = false;
    for _ in 0..5 {
        if stop.load(Ordering::SeqCst) {
            bail!("Sessão encerrada");
        }
        let endpoint = if punished { BANNED } else { CHATTERS };
        let mut req = helix(http.get(endpoint), account).query(&[
            ("broadcaster_id", channel.id.as_str()),
            ("first", if punished { "100" } else { "1000" }),
        ]);
        if !punished {
            req = req.query(&[("moderator_id", account.id.as_str())]);
        }
        if !cursor.is_empty() {
            req = req.query(&[("after", cursor.as_str())]);
        }
        let v = read_json(
            req,
            if punished {
                "Twitch: lista de contas punidas"
            } else {
                "Twitch: participantes"
            },
        )
        .await?;
        for entry in v["data"].as_array().context("Lista da Twitch inválida")? {
            if let Some(row) = RosterEntry::read(entry) {
                people.insert(row.id.clone(), row);
            }
        }
        let next = v["pagination"]["cursor"].as_str().unwrap_or("");
        more = !next.is_empty();
        if !more || next == cursor {
            break;
        }
        cursor = next.to_owned();
    }
    let mut rows = people.into_values().collect::<Vec<_>>();
    rows.sort_by_cached_key(|entry| entry.login.to_ascii_lowercase());
    Ok((rows, more))
}

fn moderation_request(
    http: &Client,
    actor: &Twitch,
    channel: &Channel,
    a: &Action,
    id: &str,
    msg: &str,
) -> Result<RequestBuilder> {
    if !user_id(id) || id == channel.id || id == actor.id {
        bail!("Conta protegida ou inválida");
    }
    let q = [
        ("broadcaster_id", channel.id.as_str()),
        ("moderator_id", actor.id.as_str()),
    ];
    let request = match a {
        Action::Timeout(_) | Action::Ban => helix(http.post(BANS), actor)
            .query(&q)
            .json(&sanction_payload(id, a)?),
        Action::Unban => helix(http.delete(BANS), actor)
            .query(&q)
            .query(&[("user_id", id)]),
        Action::Delete => {
            if !message_id(msg) {
                bail!("Selecione uma mensagem específica");
            }
            helix(http.delete(CHAT), actor)
                .query(&q)
                .query(&[("message_id", msg)])
        }
    };
    Ok(request)
}

fn unconfirmed() -> anyhow::Error {
    anyhow!(
        "Resultado não confirmado pela Twitch. Confira a ação no canal antes de tentar novamente."
    )
}

fn check_mutation_status(a: &Action, status: reqwest::StatusCode) -> Result<()> {
    use reqwest::StatusCode;
    if status.is_client_error() && status != StatusCode::REQUEST_TIMEOUT {
        bail!("A Twitch recusou a ação (HTTP {}).", status.as_u16());
    }
    let expected = match a {
        Action::Timeout(_) | Action::Ban => StatusCode::OK,
        Action::Unban | Action::Delete => StatusCode::NO_CONTENT,
    };
    if status != expected {
        return Err(unconfirmed());
    }
    Ok(())
}

pub(crate) async fn execute(
    http: &Client,
    actor: &Twitch,
    channel: &Channel,
    a: &Action,
    id: &str,
    msg: &str,
    stop: &AtomicBool,
) -> Result<()> {
    let request = moderation_request(http, actor, channel, a, id, msg)?;
    validate(http, actor).await?;
    if stop.load(Ordering::SeqCst) {
        bail!("Sessão encerrada");
    }
    let r = request.send().await.map_err(|_| unconfirmed())?;
    let status = r.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        // 401 may mean a missing role or scope, not necessarily a revoked token.
        if let Err(err) = validate(http, actor).await {
            if err.is::<InvalidTwitchSession>() {
                return Err(err);
            }
        }
    }
    check_mutation_status(a, status)?;
    if matches!(a, Action::Timeout(_) | Action::Ban) {
        let reply: Value = r.json().await.map_err(|_| unconfirmed())?;
        if reply["data"][0]["user_id"].as_str() != Some(id)
            || reply["data"][0]["broadcaster_id"].as_str() != Some(channel.id.as_str())
        {
            return Err(unconfirmed());
        }
    }
    Ok(())
}

pub fn bind(w: &MainWindow, accounts: Shared, stop: Arc<AtomicBool>, chat_stop: Arc<AtomicBool>) {
    {
        let a = accounts.clone();
        let stop = stop.clone();
        let cs = chat_stop.clone();
        let weak = w.as_weak();
        let last = std::cell::Cell::<Option<Instant>>::new(None);
        w.on_refresh_roster(move |punished| {
            if punished {
                return;
            }
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy() || w.get_chat_state() != "Online" || cs.load(Ordering::SeqCst) {
                return;
            }
            if last
                .get()
                .is_some_and(|t| t.elapsed() < Duration::from_secs(4))
            {
                w.set_roster_status("Aguarde alguns segundos antes de atualizar.".into());
                return;
            }
            // Both GET APIs use the broadcaster identity. In particular
            // Get Banned Users rejects a token whose user_id differs from broadcaster_id.
            let Some((account, channel)) = a.lock().unwrap().session() else {
                return;
            };
            last.set(Some(Instant::now()));
            w.set_roster_loading(true);
            w.set_roster_status("Consultando a Twitch…".into());
            w.set_roster_mode(punished);
            w.set_chatters(Default::default());
            w.set_selected_user("".into());
            w.set_selected_message("".into());
            let cs = cs.clone();
            task(&w, stop.clone(), move |ui| {
                Box::pin(async move {
                    let result = match client() {
                        Ok(http) => roster(&http, &account, &channel, punished, &cs).await,
                        Err(e) => Err(e),
                    };
                    ui.update(move |w| {
                        w.set_roster_loading(false);
                        if cs.load(Ordering::SeqCst)
                            || !w.get_chat_active()
                            || w.get_chat_state() != "Online"
                        {
                            return;
                        }
                        match result {
                            Ok((rows, partial)) => {
                                let len = rows.len();
                                let rows = rows
                                    .into_iter()
                                    .map(|entry| PersonRow {
                                        user_id: entry.id.into(),
                                        name: entry.login.into(),
                                    })
                                    .collect::<Vec<_>>();
                                w.set_chatters(slint::ModelRc::from(rows.as_slice()));
                                w.set_roster_status(
                                    format!(
                                        "{} listados{}.",
                                        len,
                                        if partial { " · lista parcial" } else { "" }
                                    )
                                    .into(),
                                );
                            }
                            Err(e) => w.set_roster_status(format!("{e}").into()),
                        }
                    });
                    Ok(())
                })
            });
        });
    }
    {
        let accounts = accounts.clone();
        let stop = stop.clone();
        let weak = w.as_weak();
        let last = std::cell::Cell::<Option<Instant>>::new(None);
        w.on_refresh_bans(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy() || w.get_page() != 4 {
                return;
            }
            let Some((a, channel)) = accounts.lock().unwrap().session() else {
                return;
            };
            if a.id != channel.id {
                return;
            }
            if last
                .get()
                .is_some_and(|t| t.elapsed() < Duration::from_secs(4))
            {
                return;
            }
            last.set(Some(Instant::now()));
            w.set_banned(Default::default());
            w.set_ban_pick(Default::default());
            w.set_bans_status("Consultando a Twitch…".into());
            let cancel = stop.clone();
            task(&w, stop.clone(), move |ui| {
                Box::pin(async move {
                    let result = match client() {
                        Ok(http) => roster(&http, &a, &channel, true, &cancel).await,
                        Err(e) => Err(e),
                    };
                    ui.update(move |w| {
                        if !w.get_streamer_ready() {
                            return;
                        }
                        match result {
                            Ok((entries, partial)) => {
                                let rows = entries
                                    .into_iter()
                                    .map(RosterEntry::ban_row)
                                    .collect::<Vec<_>>();
                                let status = if rows.is_empty() {
                                    "Nenhuma punição ativa.".to_string()
                                } else {
                                    format!(
                                        "{} punições ativas{}",
                                        rows.len(),
                                        if partial { " · lista parcial" } else { "" }
                                    )
                                };
                                w.set_banned(slint::ModelRc::from(rows.as_slice()));
                                w.set_bans_status(status.into());
                            }
                            Err(e) => w.set_bans_status(format!("Falha: {e}").into()),
                        }
                    });
                    Ok(())
                })
            });
        });
    }
    {
        let accounts = accounts.clone();
        let stop = stop.clone();
        let weak = w.as_weak();
        w.on_remove_ban(move |requested| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy() || !w.get_manual_actions() || w.get_page() != 4 {
                return;
            }
            let Some((a, channel)) = accounts.lock().unwrap().session() else {
                return;
            };
            if a.id != channel.id {
                return;
            }
            let row = w.get_ban_pick();
            if row.user_id != requested
                || !user_id(&requested)
                || !w.get_banned().iter().any(|x| x.user_id == requested)
            {
                return;
            }
            let id = requested.to_string();
            let name = row.name.to_string();
            let cancel = stop.clone();
            mutation_task(&w, stop.clone(), move |ui| {
                Box::pin(async move {
                    execute(&client()?, &a, &channel, &Action::Unban, &id, "", &cancel).await?;
                    ui.log(format!("[MOD] Remoção de punição confirmada para @{name}"));
                    ui.update(move |w| {
                        let rows = w
                            .get_banned()
                            .iter()
                            .filter(|r| r.user_id != id)
                            .collect::<Vec<_>>();
                        w.set_banned(slint::ModelRc::from(rows.as_slice()));
                        w.set_ban_pick(Default::default());
                        w.set_bans_status(
                            "Punição removida. Atualize para conferir a lista.".into(),
                        );
                    });
                    Ok(())
                })
            });
        });
    }
    {
        let weak = w.as_weak();
        w.on_demo_panel(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy() || w.get_chat_active() {
                return;
            }
            w.set_roster_mode(false);
            w.set_selected_user("".into());
            w.set_selected_message("".into());
            w.set_roster_status("Demonstração: nomes fictícios; nada é enviado.".into());
            w.set_chatters(slint::ModelRc::from(
                &[
                    PersonRow {
                        user_id: "1".into(),
                        name: "ana_exemplo".into(),
                    },
                    PersonRow {
                        user_id: "2".into(),
                        name: "leo_exemplo".into(),
                    },
                ][..],
            ));
            w.set_chat_lines(Default::default());
            super::chat_line_event(
                &w,
                "leo_exemplo",
                "Boa noite, pessoal!",
                "2",
                "demo-2",
                false,
            );
            super::chat_line_event(&w, "ana_exemplo", "Qual jogo é esse?", "1", "demo-1", false);
        });
    }
    {
        let weak = w.as_weak();
        w.on_panel_action(move |code| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy()
                || !w.get_manual_actions()
                || !w.get_chat_active()
                || w.get_chat_state() != "Online"
                || chat_stop.load(Ordering::SeqCst)
            {
                return;
            }
            let Some(action) = Action::from_code(code) else {
                return;
            };
            let id = w.get_selected_user().to_string();
            let msg = w.get_selected_message().to_string();
            let name = w.get_selected_name().to_string();
            let punished = w.get_selected_punished();
            let Some((actor, channel)) = accounts.lock().unwrap().session() else {
                return;
            };
            if !user_id(&id) || id == channel.id || id == actor.id {
                w.set_status("Conta protegida.".into());
                return;
            }
            let rows = w.get_chat_lines();
            if rows.iter().any(|r| r.user_id == id && r.protected) {
                w.set_status("Conta protegida ou mensagem de outro canal.".into());
                return;
            }
            let row_matches = w.get_chatters().iter().any(|r| r.user_id == id);
            let from_chat = !msg.is_empty()
                && rows
                    .iter()
                    .any(|r| r.user_id == id && r.message_id == msg && !r.protected);
            let permitted = allowed(
                &action,
                punished,
                w.get_roster_mode(),
                row_matches,
                from_chat,
            );
            if !permitted {
                w.set_status("Seleção desatualizada. Selecione novamente.".into());
                return;
            }
            let cs = chat_stop.clone();
            mutation_task(&w, stop.clone(), move |ui| {
                Box::pin(async move {
                    execute(&client()?, &actor, &channel, &action, &id, &msg, &cs).await?;
                    ui.log(format!(
                        "[MOD] {} confirmado para @{}",
                        action.label(),
                        name
                    ));
                    ui.update(move |w| {
                        if action == Action::Delete {
                            let keep = w
                                .get_chat_lines()
                                .iter()
                                .filter(|r| r.message_id != msg)
                                .collect::<Vec<_>>();
                            w.set_chat_lines(slint::ModelRc::from(keep.as_slice()));
                        } else {
                            let keep = w
                                .get_chatters()
                                .iter()
                                .filter(|r| r.user_id != id)
                                .collect::<Vec<_>>();
                            w.set_chatters(slint::ModelRc::from(keep.as_slice()));
                            w.set_roster_status(
                                "Ação confirmada. Atualize a lista quando quiser.".into(),
                            );
                        }
                        w.set_selected_user("".into());
                        w.set_selected_message("".into());
                    });
                    Ok(())
                })
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn http_failure_does_not_claim_a_mutation_was_cancelled() {
        use reqwest::StatusCode;
        assert!(check_mutation_status(&Action::Unban, StatusCode::NO_CONTENT).is_ok());
        assert!(check_mutation_status(&Action::Ban, StatusCode::OK).is_ok());
        for status in [
            StatusCode::GATEWAY_TIMEOUT,
            StatusCode::REQUEST_TIMEOUT,
            StatusCode::ACCEPTED,
        ] {
            assert!(check_mutation_status(&Action::Ban, status)
                .unwrap_err()
                .to_string()
                .contains("não confirmado"));
        }
        assert!(check_mutation_status(&Action::Ban, StatusCode::FORBIDDEN)
            .unwrap_err()
            .to_string()
            .contains("recusou"));
    }

    #[test]
    fn bans_show_official_reason_or_explicit_missing_value() {
        let entry = json!({"user_id":"17","user_login":"teste","reason":" Mensagens repetidas ",
            "expires_at":"2027-01-01T17:00:00Z","moderator_login":"mod_exemplo"});
        let row = RosterEntry::read(&entry).unwrap().ban_row();
        assert_eq!(row.reason, "Mensagens repetidas");
        assert_eq!(row.kind, "Timeout ativo");
        assert_eq!(row.expiry, "2027-01-01 17:00:00 UTC");
        assert_eq!(row.moderator, "@mod_exemplo");
        let row = RosterEntry::read(
            &json!({"user_id":"28","user_login":"teste2","reason":"","expires_at":""}),
        )
        .unwrap()
        .ban_row();
        assert_eq!(row.kind, "Banimento permanente");
        assert_eq!(row.reason, "Motivo não informado pela Twitch");
        assert!(RosterEntry::read(&json!({"user_id":"bad", "user_login":"fake"})).is_none());
    }

    #[test]
    fn moderation_keeps_moderator_and_broadcaster_distinct() {
        let http = client().unwrap();
        let actor = Twitch {
            scopes: vec![],
            id: "42".into(),
            login: "demo".into(),
            client_id: "demo-client".into(),
            token: "demo-token".into(),
        };
        let channel = Channel {
            id: "55".into(),
            login: "streamer".into(),
        };
        for action in [
            Action::Ban,
            Action::Timeout(60),
            Action::Timeout(600),
            Action::Unban,
            Action::Delete,
        ] {
            let r = moderation_request(&http, &actor, &channel, &action, "17", "msg-17")
                .unwrap()
                .build()
                .unwrap();
            let q: std::collections::BTreeMap<_, _> = r.url().query_pairs().collect();
            assert_eq!(q["broadcaster_id"], "55");
            assert_eq!(q["moderator_id"], "42");
            assert_eq!(r.headers()["authorization"], "Bearer demo-token");
            assert_eq!(r.headers()["client-id"], "demo-client");
            assert_eq!(r.url().host_str(), Some("api.twitch.tv"));
            if action == Action::Delete {
                assert_eq!(q["message_id"], "msg-17");
                assert!(moderation_request(&http, &actor, &channel, &action, "17", "").is_err());
            }
            assert!(moderation_request(&http, &actor, &channel, &action, "42", "msg-17").is_err());
        }
    }

    #[test]
    fn person_selection_is_not_a_message_selection() {
        assert!(!allowed(&Action::Delete, false, false, true, false));
        assert!(allowed(&Action::Delete, false, false, false, true));
        assert!(!allowed(&Action::Ban, true, true, true, false));
        assert!(!allowed(&Action::Unban, false, false, true, false));
        assert!(allowed(&Action::Unban, true, true, true, false));
        assert!(!allowed(&Action::Unban, true, true, false, false));
    }
    #[test]
    fn action_codes_and_payload_preserve_intent() {
        assert!(Action::from_code(0).is_none());
        assert!(Action::from_code(99).is_none());
        assert_eq!(
            sanction_payload("123", &Action::Timeout(60)).unwrap()["data"]["duration"],
            60
        );
        assert!(sanction_payload("123", &Action::Ban).unwrap()["data"]
            .get("duration")
            .is_none());
        assert!(sanction_payload("", &Action::Ban).is_err());
        assert!(sanction_payload("123", &Action::Delete).is_err());
        assert!(!message_id(""));
        assert!(!message_id("abc?def"));
    }
}
