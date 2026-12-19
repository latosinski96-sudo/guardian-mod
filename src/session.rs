use super::*;

const MOD_CHANNELS: &str = "https://api.twitch.tv/helix/moderation/channels";
const USERS: &str = "https://api.twitch.tv/helix/users";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Channel {
    pub id: String,
    pub login: String,
}

impl Channel {
    pub fn own(account: &Twitch) -> Self {
        Self {
            id: account.id.clone(),
            login: account.login.clone(),
        }
    }
}

fn user_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 24 && s.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn normalize_login(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('@');
    (!s.is_empty() && s.len() <= 25 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .then(|| s.to_ascii_lowercase())
}

fn read_channel(v: &Value, id_key: &str, login_key: &str) -> Option<Channel> {
    let id = v[id_key].as_str()?.to_owned();
    let login = normalize_login(v[login_key].as_str()?)?;
    user_id(&id).then_some(Channel { id, login })
}

async fn list(http: &Client, a: &Twitch) -> Result<(Vec<Channel>, bool)> {
    let mut channels = std::collections::BTreeMap::<String, Channel>::new();
    let mut cursor = String::new();
    for _ in 0..5 {
        let mut req =
            helix(http.get(MOD_CHANNELS), a).query(&[("user_id", a.id.as_str()), ("first", "100")]);
        if !cursor.is_empty() {
            req = req.query(&[("after", cursor.as_str())]);
        }
        let v = read_json(req, "Twitch: canais moderados").await?;
        for item in v["data"].as_array().context("Lista de canais inválida")? {
            if let Some(c) = read_channel(item, "broadcaster_id", "broadcaster_login") {
                if c.id != a.id {
                    channels.insert(c.id.clone(), c);
                }
            }
        }
        let next = v["pagination"]["cursor"].as_str().unwrap_or("");
        if next.is_empty() {
            cursor.clear();
            break;
        }
        if cursor == next {
            break;
        }
        cursor = next.to_owned();
    }
    let mut rows = channels.into_values().collect::<Vec<_>>();
    rows.sort_by(|l, r| l.login.cmp(&r.login));
    Ok((rows, !cursor.is_empty()))
}

pub(crate) async fn resolve(http: &Client, a: &Twitch, login: &str) -> Result<Channel> {
    let req = helix(http.get(USERS), a).query(&[("login", login)]);
    let v = read_json(req, "Twitch: busca de usuário").await?;
    let mut rows = v["data"]
        .as_array()
        .context("Resultado inválido")?
        .iter()
        .filter_map(|v| read_channel(v, "id", "login"))
        .filter(|row| row.login == login);
    let c = rows
        .next()
        .context("Usuário exato não encontrado na Twitch")?;
    if rows.next().is_some() {
        bail!("Mais de uma conta encontrada");
    }
    Ok(c)
}

pub(crate) fn clear_target(w: &MainWindow) {
    w.set_held_items("[]".into());
    w.set_command_result("".into());
    w.set_command_items("".into());
    w.set_target_login("".into());
    w.set_target_own(false);
    w.set_manual_actions(false);
    w.set_chat_lines(Default::default());
    w.set_chatters(Default::default());
    w.set_activity("[GUARDIAN] Sessão não selecionada.".into());
    w.set_events("Nenhuma sessão selecionada.".into());
    w.set_banned(Default::default());
    w.set_ban_pick(Default::default());
    w.set_bans_status("Atualize para consultar a Twitch.".into());
    w.set_selected_user("".into());
    w.set_selected_message("".into());
    w.set_review_id("".into());
    w.set_review_ready(false);
    w.set_review_count(0);
    w.set_review_text("Nenhuma revisão pendente.".into());
    w.set_unban_login("".into());
    w.set_unban_resolved("".into());
}

fn choose_channel(w: &MainWindow, accounts: &Shared, pending: &Pending, id: &str) {
    let mut state = accounts.lock().unwrap();
    let Some(account) = state.streamer.as_ref() else {
        return;
    };
    let channel = if id.is_empty() {
        Channel::own(account)
    } else {
        let Some(c) = state.moderated.iter().find(|c| c.id.as_str() == id) else {
            return;
        };
        c.clone()
    };
    let own = channel.id == account.id;
    state.target = Some(channel.clone());
    state.unban_candidate = None;
    drop(state);
    pending.lock().unwrap().clear();
    clear_target(w);
    w.set_target_own(own);
    w.set_target_login(channel.login.clone().into());
    w.set_status(format!("Sessão selecionada: @{}", channel.login).into());
    w.set_page(2);
}

pub(crate) fn after_login(w: &MainWindow, accounts: &Shared, pending: &Pending) {
    if w.get_entry_role() == 1 {
        choose_channel(w, accounts, pending, "");
    } else {
        w.set_page(5);
    }
}

pub(crate) fn bind(w: &MainWindow, accounts: Shared, stop: Arc<AtomicBool>, pending: Pending) {
    {
        let a = accounts.clone();
        let p = pending.clone();
        let weak = w.as_weak();
        w.on_choose_entry(move |role| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy() || w.get_chat_active() || w.get_page() != 0 || !matches!(role, 1 | 2) {
                return;
            }
            w.set_entry_role(role);
            if !w.get_streamer_ready() {
                w.set_page(1);
            } else {
                after_login(&w, &a, &p);
            }
        });
    }
    {
        let a = accounts.clone();
        let stop = stop.clone();
        let weak = w.as_weak();
        w.on_list_channels(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_chat_active() || w.get_busy() || w.get_page() != 5 {
                return;
            }
            let Some(account) = a.lock().unwrap().streamer.clone() else {
                return;
            };
            w.set_channel_status("Consultando canais na Twitch…".into());
            w.set_channel_rows(Default::default());
            a.lock().unwrap().moderated.clear();
            let a = a.clone();
            task(&w, stop.clone(), move |ui| {
                Box::pin(async move {
                    let result = match client() {
                        Ok(http) => list(&http, &account).await,
                        Err(err) => Err(err),
                    };
                    ui.update(move |w| {
                        if !w.get_streamer_ready() {
                            return;
                        }
                        match result {
                            Ok((channels, partial)) => {
                                let rows = channels
                                    .iter()
                                    .map(|c| PersonRow {
                                        user_id: c.id.clone().into(),
                                        name: c.login.clone().into(),
                                    })
                                    .collect::<Vec<_>>();
                                a.lock().unwrap().moderated = channels;
                                w.set_channel_status(if rows.is_empty() {
                                    "A Twitch não retornou canais moderados.".into()
                                } else {
                                    format!(
                                        "{} canais{}",
                                        rows.len(),
                                        if partial { " · lista parcial" } else { "" }
                                    )
                                    .into()
                                });
                                w.set_channel_rows(slint::ModelRc::from(rows.as_slice()));
                            }
                            Err(err) => w.set_channel_status(format!("{err}").into()),
                        }
                    });
                    Ok(())
                })
            });
        });
    }
    {
        let a = accounts.clone();
        let weak = w.as_weak();
        w.on_choose_session(move |id| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_chat_active() || w.get_busy() || w.get_page() != 5 {
                return;
            }
            choose_channel(&w, &a, &pending, id.as_str());
        });
    }
    {
        let a = accounts.clone();
        let stop = stop.clone();
        let weak = w.as_weak();
        w.on_lookup_unban(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy() || !w.get_manual_actions() || w.get_page() != 6 {
                return;
            }
            let Some(login) = normalize_login(&w.get_unban_login()) else {
                w.set_status("Digite um @usuário válido.".into());
                return;
            };
            let Some((actor, channel)) = a.lock().unwrap().session() else {
                return;
            };
            if actor.id == channel.id {
                return;
            }
            a.lock().unwrap().unban_candidate = None;
            w.set_unban_resolved("".into());
            let a = a.clone();
            task(&w, stop.clone(), move |ui| {
                Box::pin(async move {
                    let account = resolve(&client()?, &actor, &login).await?;
                    if account.id == actor.id || account.id == channel.id {
                        bail!("Conta protegida.");
                    }
                    ui.update(move |w| {
                        if !w.get_streamer_ready()
                            || w.get_page() != 6
                            || normalize_login(&w.get_unban_login()).as_deref()
                                != Some(&account.login)
                        {
                            return;
                        }
                        w.set_unban_resolved(account.login.clone().into());
                        a.lock().unwrap().unban_candidate = Some((channel, account));
                    });
                    Ok(())
                })
            });
        });
    }
    {
        let weak = w.as_weak();
        w.on_confirm_unban(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy() || !w.get_manual_actions() || w.get_page() != 6 {
                return;
            }
            let mut state = accounts.lock().unwrap();
            let Some((actor, channel)) = state.session() else {
                return;
            };
            let Some((candidate_channel, candidate)) = state.unban_candidate.take() else {
                return;
            };
            if candidate_channel != channel
                || actor.id == channel.id
                || normalize_login(&w.get_unban_login()).as_deref() != Some(&candidate.login)
                || w.get_unban_resolved() != candidate.login
            {
                return;
            }
            drop(state);
            w.set_unban_resolved("".into());
            let cancel = stop.clone();
            mutation_task(&w, stop.clone(), move |ui| {
                Box::pin(async move {
                    let http = client()?;
                    let target = resolve(&http, &actor, &candidate.login).await?;
                    if target.id != candidate.id {
                        bail!("A conta encontrada mudou. Busque novamente.");
                    }
                    panel::execute(
                        &http,
                        &actor,
                        &channel,
                        &panel::Action::Unban,
                        &target.id,
                        "",
                        &cancel,
                    )
                    .await?;
                    ui.log(format!(
                        "[MOD] Punição de @{} removida no canal @{}",
                        target.login, channel.login
                    ));
                    ui.update(|w| w.set_unban_login("".into()));
                    Ok(())
                })
            });
        });
    }
}

#[test]
fn channel_identity_and_exact_login_are_separate() {
    let row = json!({"broadcaster_id":"42","broadcaster_login":"Streamer_OK"});
    assert_eq!(
        read_channel(&row, "broadcaster_id", "broadcaster_login")
            .unwrap()
            .login,
        "streamer_ok"
    );
    assert_eq!(normalize_login(" @Conta_7 ").as_deref(), Some("conta_7"));
    assert!(normalize_login("https://twitch.tv/conta").is_none());
    assert!(normalize_login("conta extra").is_none());
}
