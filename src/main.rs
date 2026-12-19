#![recursion_limit = "256"]
#![cfg_attr(windows, windows_subsystem = "windows")]
mod assistant;
#[cfg(any(windows, test))]
mod commands;
mod panel;
mod session;
use session::Channel;
mod setup;
#[cfg(any(windows, test))]
mod web_bridge;
#[cfg(windows)]
mod web_window;
#[cfg(all(windows, test))]
mod windows_ui;
use anyhow::{anyhow, bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, RequestBuilder};
use serde_json::{json, Value};
use slint::{ComponentHandle, Model};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};
slint::include_modules!();
const SESSION_SCOPE: &str = concat!(
    "user:read:chat user:read:moderated_channels moderator:read:chatters moderation:read ",
    "moderator:manage:chat_messages moderator:manage:banned_users"
);

#[derive(Clone)]
struct Ui(slint::Weak<MainWindow>);
impl Ui {
    fn update(&self, f: impl FnOnce(MainWindow) + Send + 'static) {
        let _ = self.0.upgrade_in_event_loop(f);
    }
    fn status(&self, msg: impl Into<String>) {
        let msg = msg.into();
        self.update(move |w| w.set_status(msg.into()));
    }
    fn log(&self, msg: impl Into<String>) {
        let msg = msg.into();
        self.update(move |w| append(&w, &msg));
    }
}
fn append(w: &MainWindow, msg: &str) {
    let events = w.get_events();
    let recent = std::iter::once(msg)
        .chain(events.lines())
        .take(3)
        .collect::<Vec<_>>()
        .join("\n");
    w.set_events(recent.into());
    append_history(w, msg);
}
fn append_history(w: &MainWindow, msg: &str) {
    let old = w.get_activity();
    let mut lines: Vec<&str> = old.as_str().lines().collect();
    lines.extend(msg.lines());
    let start = lines.len().saturating_sub(150);
    w.set_activity(lines[start..].join("\n").into());
}
#[cfg(test)]
fn chat_line(w: &MainWindow, name: &str, body: &str) {
    chat_line_event(w, name, body, "", "", false);
}
fn chat_line_event(w: &MainWindow, name: &str, body: &str, uid: &str, id: &str, protected: bool) {
    let mut lines = vec![ChatEntry {
        name: name.into(),
        body: body.into(),
        user_id: uid.into(),
        message_id: id.into(),
        protected,
    }];
    lines.extend(w.get_chat_lines().iter().take(49));
    w.set_chat_lines(slint::ModelRc::from(lines.as_slice()));
    append_history(w, &format!("{name}: {body}"));
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(25))
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}
async fn read_json(req: RequestBuilder, service: &str) -> Result<Value> {
    let res = req
        .send()
        .await
        .map_err(|_| anyhow!("{}: falha de conexão ou timeout", service))?;
    let status = res.status();
    if !status.is_success() {
        bail!(
            "{}: HTTP {}. Confira a conta e as permissões da Twitch.",
            service,
            status.as_u16()
        );
    }
    res.json()
        .await
        .map_err(|_| anyhow!("{}: resposta inválida", service))
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("Campo ausente: {key}"))
}
const TWITCH_ACTIVATE: &str = "https://www.twitch.tv/activate";

fn activation_code(v: &Value) -> Result<&str> {
    let code = field(v, "user_code")?.trim();
    if code.is_empty()
        || code.len() > 32
        || !code.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        bail!("A Twitch não forneceu um código de ativação válido.");
    }
    Ok(code)
}

fn show_activation(w: &MainWindow, code: &str) {
    w.set_page(1);
    w.set_auth_code(code.into());
    w.set_status("Copie o código e clique em Abrir Twitch.".into());
}

async fn device_login(http: &Client, client_id: &str, scope: &str, ui: &Ui) -> Result<String> {
    let v = read_json(
        http.post("https://id.twitch.tv/oauth2/device")
            .form(&[("client_id", client_id), ("scopes", scope)]),
        "Twitch OAuth",
    )
    .await?;
    let code = activation_code(&v)?.to_owned();
    let device = field(&v, "device_code")?;
    // Keep the code visible before the user opens the fixed official page.
    ui.update(move |w| show_activation(&w, &code));
    let mut interval = v["interval"].as_u64().unwrap_or(5).max(5);
    let expires =
        Instant::now() + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(600).min(1800));
    while Instant::now() < expires {
        let remaining = expires.saturating_duration_since(Instant::now());
        sleep(Duration::from_secs(interval).min(remaining)).await;
        if Instant::now() >= expires {
            break;
        }
        let r = http
            .post("https://id.twitch.tv/oauth2/token")
            .form(&[
                ("client_id", client_id),
                ("scopes", scope),
                ("device_code", device),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ])
            .send()
            .await
            .map_err(|_| anyhow!("Twitch: falha no login"))?;
        let status = r.status();
        let data: Value = r.json().await.context("Resposta OAuth inválida")?;
        if status.is_success() {
            return Ok(field(&data, "access_token")?.to_owned());
        }
        match data["error"]
            .as_str()
            .filter(|x| *x == "authorization_pending" || *x == "slow_down")
            .or_else(|| data["message"].as_str())
            .unwrap_or("")
        {
            "authorization_pending" => {}
            "slow_down" => interval += 5,
            _ => bail!(
                "Autorização negada, expirada ou inválida (HTTP {}).",
                status.as_u16()
            ),
        }
    }
    bail!("Código Twitch expirou. Conecte novamente.")
}
#[derive(Clone)]
struct Twitch {
    client_id: String,
    token: String,
    id: String,
    login: String,
    scopes: Vec<String>,
}
#[derive(Default)]
struct Accounts {
    streamer: Option<Twitch>,
    target: Option<Channel>,
    moderated: Vec<Channel>,
    unban_candidate: Option<(Channel, Channel)>,
    validation_next: Option<Instant>,
    validation_running: bool,
}
impl Accounts {
    fn session(&self) -> Option<(Twitch, Channel)> {
        Some((self.streamer.clone()?, self.target.clone()?))
    }
}
type Shared = Arc<Mutex<Accounts>>;
fn helix(req: RequestBuilder, a: &Twitch) -> RequestBuilder {
    req.header("Client-Id", a.client_id.as_str())
        .bearer_auth(&a.token)
}
const TOKEN_RECHECK: Duration = Duration::from_secs(55 * 60);
const TOKEN_RETRY: Duration = Duration::from_secs(60);

#[derive(Debug)]
struct InvalidTwitchSession;
impl std::fmt::Display for InvalidTwitchSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("A autorização da Twitch não é mais válida. Conecte novamente.")
    }
}
impl std::error::Error for InvalidTwitchSession {}

fn validated_identity(v: &Value, a: &Twitch) -> Result<()> {
    if field(v, "client_id")? != a.client_id.as_str() || field(v, "user_id")? != a.id.as_str() {
        return Err(InvalidTwitchSession.into());
    }
    Ok(())
}

fn check_validation_status(status: reqwest::StatusCode) -> Result<()> {
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(InvalidTwitchSession.into());
    }
    if !status.is_success() {
        bail!(
            "Não foi possível validar a sessão Twitch (HTTP {}).",
            status.as_u16()
        );
    }
    Ok(())
}

async fn validate(http: &Client, a: &Twitch) -> Result<()> {
    let r = http
        .get("https://id.twitch.tv/oauth2/validate")
        .header("Authorization", format!("OAuth {}", a.token))
        .send()
        .await
        .map_err(|_| anyhow!("A Twitch não respondeu à validação de sessão."))?;
    check_validation_status(r.status())?;
    let v: Value = r
        .json()
        .await
        .map_err(|_| anyhow!("Validação Twitch: resposta inválida."))?;
    validated_identity(&v, a)
}

fn disconnect(w: &MainWindow, accounts: &Shared, pending: &Pending, chat_stop: &AtomicBool) {
    chat_stop.store(true, Ordering::SeqCst);
    *accounts.lock().unwrap() = Accounts::default();
    pending.lock().unwrap().clear();
    session::clear_target(w);
    w.set_channel_rows(Default::default());
    w.set_channel_status("Conecte sua conta Twitch.".into());
    w.set_streamer_account("Desconectado".into());
    w.set_streamer_ready(false);
    w.set_auth_code("—".into());
    w.set_chat_state("Offline".into());
    w.set_bans_status("Conecte sua conta Twitch para ver as punições.".into());
}

fn bind_token_watch(w: &MainWindow, accounts: Shared) -> slint::Timer {
    let timer = slint::Timer::default();
    let weak = w.as_weak();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(15),
        move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let snapshot = {
                let mut state = accounts.lock().unwrap();
                if state.validation_running
                    || !state.validation_next.is_some_and(|t| t <= Instant::now())
                {
                    return;
                }
                let Some(account) = state.streamer.clone() else {
                    return;
                };
                state.validation_running = true;
                account
            };
            let ui = Ui(w.as_weak());
            let accounts = accounts.clone();
            std::thread::spawn(move || {
                let result = (|| -> Result<()> {
                    let http = client()?;
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?
                        .block_on(validate(&http, &snapshot))
                })();
                ui.update(move |w| {
                    let mut state = accounts.lock().unwrap();
                    if !state.streamer.as_ref().is_some_and(|a| {
                        a.id == snapshot.id
                            && a.client_id == snapshot.client_id
                            && a.token == snapshot.token
                    }) {
                        return;
                    }
                    state.validation_running = false;
                    state.validation_next = Some(
                        Instant::now()
                            + if result.is_ok() {
                                TOKEN_RECHECK
                            } else {
                                TOKEN_RETRY
                            },
                    );
                    drop(state);
                    if let Err(err) = result {
                        if err.is::<InvalidTwitchSession>() {
                            w.invoke_invalidate_session();
                        }
                    }
                });
            });
        },
    );
    timer
}
async fn twitch_login(http: &Client, client_id: &str, scope: &str, ui: &Ui) -> Result<Twitch> {
    let token = device_login(http, client_id, scope, ui).await?;
    let v = read_json(
        http.get("https://id.twitch.tv/oauth2/validate")
            .header("Authorization", format!("OAuth {token}")),
        "Twitch validação",
    )
    .await?;
    if field(&v, "client_id")? != client_id {
        bail!("Client ID divergente");
    }
    let scopes = v["scopes"].as_array().context("Escopos Twitch ausentes")?;
    if !scope
        .split_whitespace()
        .all(|s| scopes.iter().any(|x| x.as_str() == Some(s)))
    {
        bail!("Permissões de chat insuficientes");
    }
    Ok(Twitch {
        client_id: client_id.to_owned(),
        token,
        scopes: scopes
            .iter()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect(),
        id: field(&v, "user_id")?.to_owned(),
        login: field(&v, "login")?.to_owned(),
    })
}
const REVIEW_TTL: Duration = Duration::from_secs(180);
const REVIEW_CAP: usize = 30;

#[derive(Clone)]
struct Review {
    id: String,
    user_id: String,
    name: String,
    text: String,
    channel: String,
    created: Instant,
    reason: &'static str,
}
type Pending = Arc<Mutex<std::collections::VecDeque<Review>>>;
struct ChatPolicy {
    repeat: bool,
    blocked: Vec<String>,
    pending: Pending,
}

fn show_queue(w: &MainWindow, pending: &Pending) {
    let mut q = pending.lock().unwrap();
    q.retain(|r| r.created.elapsed() <= REVIEW_TTL);
    w.set_review_count(q.len() as i32);
    w.set_review_ready(!q.is_empty());
    if let Some(r) = q.front() {
        w.set_review_id(r.id.as_str().into());
        w.set_review_text(format!("{} · {}\n{}", r.reason, r.name, r.text).into());
    } else {
        w.set_review_id("".into());
        w.set_review_text("Nenhuma revisão pendente".into());
    }
}

fn enqueue(pending: &Pending, review: Review, ui: &Ui) {
    let mut q = pending.lock().unwrap();
    q.retain(|r| r.created.elapsed() <= REVIEW_TTL);
    if q.len() < REVIEW_CAP && !q.iter().any(|item| item.id == review.id) {
        q.push_back(review);
        drop(q);
        let p = pending.clone();
        ui.update(move |w| show_queue(&w, &p));
    }
}

fn take_current(p: &Pending, displayed_id: &str) -> Option<Review> {
    let mut q = p.lock().unwrap();
    if !displayed_id.is_empty()
        && q.front()
            .is_some_and(|r| r.id == displayed_id && r.created.elapsed() <= REVIEW_TTL)
    {
        q.pop_front()
    } else {
        None
    }
}

fn chat_subscription(a: &Twitch, channel: &Channel, sid: &str) -> Value {
    json!({
        "type":"channel.chat.message", "version":"1",
        "condition":{"broadcaster_user_id":channel.id,"user_id":a.id},
        "transport":{"method":"websocket","session_id":sid}
    })
}

async fn chat(
    a: Twitch,
    channel: Channel,
    ui: Ui,
    stop: Arc<AtomicBool>,
    policy: ChatPolicy,
) -> Result<()> {
    let mut repeated = assistant::Repetition::default();
    let http = client()?;
    validate(&http, &a).await?;
    let (mut ws, _) = timeout(
        Duration::from_secs(15),
        connect_async("wss://eventsub.wss.twitch.tv/ws"),
    )
    .await
    .context("Timeout WebSocket")??;
    let mut subscribed = false;
    let mut seen = std::collections::VecDeque::<String>::new();
    let mut wait = Duration::from_secs(20);
    loop {
        let incoming = tokio::select! {v=timeout(wait,ws.next())=>v,_=async{while !stop.load(Ordering::SeqCst){sleep(Duration::from_millis(150)).await;}}=>return Ok(())};
        let incoming = incoming
            .context("Sem eventos Twitch; reconecte")?
            .context("WebSocket encerrado")??;
        let text = match incoming {
            Message::Text(t) => t,
            Message::Ping(p) => {
                ws.send(Message::Pong(p)).await?;
                continue;
            }
            Message::Close(_) => bail!("Twitch encerrou a conexão"),
            _ => continue,
        };
        let event: Value = serde_json::from_str(text.as_ref())?;
        match event["metadata"]["message_type"].as_str().unwrap_or("") {
            "session_welcome" if !subscribed => {
                let session = &event["payload"]["session"];
                let sid = field(session, "id")?;
                wait = Duration::from_secs(
                    session["keepalive_timeout_seconds"].as_u64().unwrap_or(30) + 10,
                );
                let request = helix(
                    http.post("https://api.twitch.tv/helix/eventsub/subscriptions"),
                    &a,
                );
                let payload = chat_subscription(&a, &channel, sid);
                read_json(request.json(&payload), "Twitch EventSub").await?;
                subscribed = true;
                #[cfg(any(windows, test))]
                if a.scopes.iter().any(|s| s == "moderator:manage:automod") {
                    for topic in ["automod.message.hold", "automod.message.update"] {
                        let payload = json!({"type":topic,"version":"2",
                          "condition":{"broadcaster_user_id":channel.id,"moderator_user_id":a.id},
                          "transport":{"method":"websocket","session_id":sid}});
                        let req = helix(
                            http.post("https://api.twitch.tv/helix/eventsub/subscriptions"),
                            &a,
                        )
                        .json(&payload);
                        if read_json(req, "Twitch AutoMod").await.is_err() {
                            ui.log("[AUTOMOD] A Twitch não habilitou a assinatura. Confira as permissões.");
                        }
                    }
                }
                ui.log(format!("[CHAT] Canal {} conectado.", channel.login));
                ui.update(|w| {
                    if !w.get_streamer_ready() {
                        return;
                    }
                    w.set_chat_state("Online".into());
                    w.invoke_refresh_roster(false);
                });
            }
            "notification" if subscribed => {
                let e = &event["payload"]["event"];
                if e["broadcaster_user_id"].as_str() != Some(channel.id.as_str()) {
                    continue;
                }
                let ty = event["payload"]["subscription"]["type"]
                    .as_str()
                    .unwrap_or("");
                #[cfg(any(windows, test))]
                if ty == "automod.message.hold" || ty == "automod.message.update" {
                    let native = event["payload"]["subscription"]["condition"]["moderator_user_id"]
                        .as_str()
                        == Some(a.id.as_str());
                    if native {
                        let e = e.clone();
                        let login = channel.login.clone();
                        let added = ty == "automod.message.hold";
                        ui.update(move |w| {
                            if w.get_target_login() == login.as_str() && w.get_chat_active() {
                                commands::held_event(&w, &e, added);
                            }
                        });
                    }
                    continue;
                }
                if ty != "channel.chat.message" {
                    continue;
                }
                let id = e["message_id"].as_str().unwrap_or("");
                if id.is_empty() || seen.iter().any(|x| x == id) {
                    continue;
                }
                seen.push_back(id.to_owned());
                if seen.len() > 500 {
                    seen.pop_front();
                }
                let name = e["chatter_user_login"].as_str().unwrap_or("viewer");
                let msg = e["message"]["text"].as_str().unwrap_or("");
                let uid = e["chatter_user_id"].as_str().unwrap_or("");
                let label = name.to_owned();
                let text = assistant::message(msg);
                let display = text.clone();
                let protected = e["badges"].as_array().is_some_and(|xs| {
                    xs.iter()
                        .any(|x| matches!(x["set_id"].as_str(), Some("moderator" | "broadcaster")))
                });
                let shared_other = e["source_broadcaster_user_id"]
                    .as_str()
                    .is_some_and(|id| !id.is_empty() && id != channel.id);
                let row_uid = uid.to_owned();
                let row_id = id.to_owned();
                let protect_row =
                    uid.is_empty() || uid == a.id || uid == channel.id || protected || shared_other;
                ui.update(move |w| {
                    if w.get_streamer_ready() {
                        chat_line_event(&w, &label, &display, &row_uid, &row_id, protect_row);
                    }
                });
                if uid.is_empty()
                    || uid == a.id
                    || uid == channel.id
                    || protected
                    || shared_other
                    || text.is_empty()
                {
                    continue;
                }
                let mut review = Review {
                    id: id.to_owned(),
                    user_id: uid.to_owned(),
                    name: name.to_owned(),
                    text,
                    channel: channel.id.clone(),
                    created: Instant::now(),
                    reason: "",
                };
                let repeated_now =
                    policy.repeat && repeated.observe(review.created, uid, &review.text);
                if assistant::blocked_link(&review.text, &policy.blocked) {
                    review.reason = "Domínio da lista de bloqueio";
                    enqueue(&policy.pending, review, &ui);
                } else if repeated_now {
                    review.reason = "Mesma mensagem 3 vezes em 20 s";
                    enqueue(&policy.pending, review, &ui);
                }
            }
            "session_reconnect" => bail!("Twitch solicitou reconexão; inicie o chat novamente"),
            "revocation" => {
                if event["payload"]["subscription"]["status"].as_str()
                    == Some("authorization_revoked")
                {
                    return Err(InvalidTwitchSession.into());
                }
                bail!("A assinatura do chat foi encerrada pela Twitch.");
            }
            _ => {}
        }
    }
}
type TaskFuture = std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send>>;
type TaskFunction = Box<dyn FnOnce(Ui) -> TaskFuture + Send>;

fn task(w: &MainWindow, stop: Arc<AtomicBool>, f: impl FnOnce(Ui) -> TaskFuture + Send + 'static) {
    run_task(w, stop, false, Box::new(f));
}

fn mutation_task(
    w: &MainWindow,
    stop: Arc<AtomicBool>,
    f: impl FnOnce(Ui) -> TaskFuture + Send + 'static,
) {
    // The confirmation screen is the cancellation point. After confirmation, wait
    // for the result instead of dropping a potentially already-dispatched request.
    run_task(w, stop, true, Box::new(f));
}

fn cancellation_allowed(busy: bool, action_pending: bool) -> bool {
    busy && !action_pending
}

fn run_task(w: &MainWindow, stop: Arc<AtomicBool>, mutation: bool, f: TaskFunction) {
    if w.get_busy() {
        return;
    }
    stop.store(false, Ordering::SeqCst);
    w.set_action_pending(mutation);
    w.set_busy(true);
    if mutation {
        w.set_status("Aguardando o resultado da ação na Twitch…".into());
    }
    let ui = Ui(w.as_weak());
    std::thread::spawn(move || {
        let result = (|| -> Result<()> {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            rt.block_on(async {
                if mutation {
                    f(ui.clone()).await
                } else {
                    tokio::select! {
                        r = f(ui.clone()) => r,
                        _ = async {
                            while !stop.load(Ordering::SeqCst) { sleep(Duration::from_millis(150)).await; }
                        } => Err(anyhow!("Operação cancelada"))
                    }
                }
            })
        })();
        ui.update(move |w| {
            w.set_busy(false);
            w.set_action_pending(false);
            w.set_auth_code("—".into());
            match result {
                Ok(()) => w.set_status(if mutation {
                    "Ação confirmada pela Twitch".into()
                } else {
                    "Operação concluída".into()
                }),
                Err(e) if e.is::<InvalidTwitchSession>() => w.invoke_invalidate_session(),
                Err(e) => w.set_status(format!("{e}").into()),
            }
        });
    });
}

struct App {
    w: MainWindow,
    #[cfg(any(windows, test))]
    accounts: Shared,
    stop: Arc<AtomicBool>,
    chat_stop: Arc<AtomicBool>,
    _timers: [slint::Timer; 3],
}
impl Drop for App {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.chat_stop.store(true, Ordering::SeqCst);
    }
}
fn init() -> Result<App> {
    let w = MainWindow::new().map_err(|e| anyhow!("Interface: {e}"))?;
    let pending: Pending = Arc::new(Mutex::new(Default::default()));
    setup::bind(&w);
    let accounts: Shared = Arc::new(Mutex::new(Accounts::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let chat_stop = Arc::new(AtomicBool::new(false));
    panel::bind(&w, accounts.clone(), stop.clone(), chat_stop.clone());
    session::bind(&w, accounts.clone(), stop.clone(), pending.clone());
    let _token_watch = bind_token_watch(&w, accounts.clone());
    {
        let weak = w.as_weak();
        w.window().on_close_requested(move || {
            if let Some(w) = weak.upgrade() {
                if w.get_action_pending() {
                    w.set_status("Aguarde a resposta da Twitch antes de fechar.".into());
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    {
        let weak = w.as_weak();
        let a = accounts.clone();
        let p = pending.clone();
        let cs = chat_stop.clone();
        w.on_invalidate_session(move || {
            if let Some(w) = weak.upgrade() {
                disconnect(&w, &a, &p, &cs);
                w.set_status(InvalidTwitchSession.to_string().into());
                w.set_page(1);
            }
        });
    }

    {
        let weak = w.as_weak();
        w.on_open_activation(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if !w.get_busy() || w.get_auth_code() == "—" {
                return;
            }
            if webbrowser::open(TWITCH_ACTIVATE).is_err() {
                w.set_status("Abra twitch.tv/activate manualmente e cole o código.".into());
            }
        });
    }
    {
        let weak = w.as_weak();
        let a = accounts.clone();
        let stop = stop.clone();
        let p = pending.clone();
        w.on_login_twitch(move || {
            if let Some(w) = weak.upgrade() {
                if w.get_busy() || w.get_chat_active() {
                    return;
                }
                let id = w.get_client_id().trim().to_owned();
                if id.is_empty() {
                    w.set_status("Informe o Client ID público da Twitch".into());
                    return;
                }
                let a = a.clone();
                let p = p.clone();
                #[cfg(any(windows, test))]
                let scopes = commands::scopes(w.get_command_packs() as u32, w.get_entry_role());
                #[cfg(not(any(windows, test)))]
                let scopes = SESSION_SCOPE.to_string();
                task(&w, stop.clone(), move |ui| {
                    Box::pin(async move {
                        ui.status("Solicitando o código de ativação à Twitch…");
                        let v = twitch_login(&client()?, &id, &scopes, &ui).await?;
                        let login = v.login.clone();
                        ui.update(move |w| {
                            *a.lock().unwrap() = Accounts {
                                streamer: Some(v),
                                validation_next: Some(Instant::now() + TOKEN_RECHECK),
                                ..Default::default()
                            };
                            session::clear_target(&w);
                            w.set_channel_rows(Default::default());
                            w.set_channel_status("Clique em Listar meus canais moderados.".into());
                            w.set_streamer_account(login.into());
                            w.set_streamer_ready(true);
                            session::after_login(&w, &a, &p);
                        });
                        Ok(())
                    })
                });
            }
        });
    }
    {
        let weak = w.as_weak();
        let a = accounts.clone();
        let p = pending.clone();
        let cs = chat_stop.clone();
        w.on_logout_twitch(move || {
            if let Some(w) = weak.upgrade() {
                if w.get_busy() || w.get_chat_active() {
                    return;
                }
                disconnect(&w, &a, &p, &cs);
                w.set_status("Conta Twitch desconectada.".into());
            }
        });
    }
    {
        let weak = w.as_weak();
        let a = accounts.clone();
        let cs = chat_stop.clone();
        let p = pending.clone();
        w.on_start_chat(move || {
            if let Some(w) = weak.upgrade() {
                if w.get_busy() || w.get_chat_active() {
                    return;
                }
                let Some((streamer, channel)) = a.lock().unwrap().session() else {
                    w.set_page(0);
                    return;
                };
                let blocked = match assistant::blocked_domains(&w.get_blocked_domains()) {
                    Ok(domains) => domains,
                    Err(e) => {
                        w.set_status(e.into());
                        return;
                    }
                };
                let policy = ChatPolicy {
                    repeat: w.get_repeat_rule(),
                    blocked,
                    pending: p.clone(),
                };
                p.lock().unwrap().clear();
                show_queue(&w, &p);
                cs.store(false, Ordering::SeqCst);
                w.set_chat_active(true);
                w.set_chat_state("Conectando".into());
                w.set_chat_lines(Default::default());
                w.set_held_items("[]".into());
                w.set_chatters(Default::default());
                w.set_roster_mode(false);
                w.set_roster_status("Aguardando a Twitch…".into());
                w.set_selected_user("".into());
                w.set_selected_message("".into());
                let ui = Ui(w.as_weak());
                let cs = cs.clone();
                std::thread::spawn(move || {
                    let session_stop = cs.clone();
                    let result = (|| -> Result<()> {
                        tokio::runtime::Builder::new_multi_thread()
                            .enable_all()
                            .build()?
                            .block_on(chat(streamer, channel, ui.clone(), cs, policy))
                    })();
                    session_stop.store(true, Ordering::SeqCst);
                    ui.update(move |w| {
                        w.set_chat_active(false);
                        w.set_held_items("[]".into());
                        w.set_review_ready(false);
                        w.set_review_count(0);
                        w.set_review_id("".into());
                        w.set_review_text("Sessão encerrada".into());
                        w.set_chat_state("Offline".into());
                        w.set_chatters(Default::default());
                        w.set_selected_user("".into());
                        w.set_selected_message("".into());
                        w.set_roster_status("Chat desconectado.".into());
                        if let Err(e) = result {
                            if e.is::<InvalidTwitchSession>() {
                                w.invoke_invalidate_session();
                            } else {
                                append(&w, &format!("[CHAT] {e}"));
                            }
                        }
                    });
                });
            }
        });
    }
    {
        let cs = chat_stop.clone();
        let weak = w.as_weak();
        w.on_stop_chat(move || {
            if weak.upgrade().is_some_and(|w| !w.get_action_pending()) {
                cs.store(true, Ordering::SeqCst);
            }
        });
    }
    {
        let weak = w.as_weak();
        let p = pending.clone();
        w.on_dismiss_review(move || {
            if let Some(w) = weak.upgrade() {
                let _ = take_current(&p, &w.get_review_id());
                show_queue(&w, &p);
            }
        });
    }
    {
        let weak = w.as_weak();
        let p = pending.clone();
        let a = accounts.clone();
        let st = stop.clone();
        let cs = chat_stop.clone();
        w.on_apply_review(move |timeout_user| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if w.get_busy()
                || !w.get_chat_active()
                || !w.get_manual_actions()
                || !w.get_review_ready()
                || cs.load(Ordering::SeqCst)
            {
                return;
            }
            let Some((actor, channel)) = a.lock().unwrap().session() else {
                return;
            };
            let target = take_current(&p, &w.get_review_id());
            show_queue(&w, &p);
            let Some(t) = target else {
                return;
            };
            if t.created.elapsed() > Duration::from_secs(180) {
                w.set_status("Revisão expirada".into());
                return;
            }
            if t.channel != channel.id
                || t.user_id == channel.id
                || t.user_id == actor.id
                || t.id.is_empty()
            {
                return;
            }
            let cs = cs.clone();
            mutation_task(&w, st.clone(), move |ui| {
                Box::pin(async move {
                    if t.created.elapsed() > REVIEW_TTL {
                        bail!("Revisão expirada");
                    }
                    let action = if timeout_user {
                        panel::Action::Timeout(60)
                    } else {
                        panel::Action::Delete
                    };
                    panel::execute(
                        &client()?,
                        &actor,
                        &channel,
                        &action,
                        &t.user_id,
                        &t.id,
                        &cs,
                    )
                    .await?;
                    ui.log(format!("[MOD] Ação humana confirmada para {}", t.name));
                    Ok(())
                })
            });
        });
    }
    let roster_timer = slint::Timer::default();
    {
        let weak = w.as_weak();
        roster_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(45),
            move || {
                if let Some(w) = weak.upgrade() {
                    if w.get_page() == 2
                        && w.get_chat_state() == "Online"
                        && !w.get_busy()
                        && !w.get_roster_mode()
                        && w.get_selected_user().is_empty()
                    {
                        w.invoke_refresh_roster(false);
                    }
                }
            },
        );
    }
    let timer = slint::Timer::default();
    {
        let weak = w.as_weak();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(2),
            move || {
                if let Some(w) = weak.upgrade() {
                    if w.get_review_ready() {
                        show_queue(&w, &pending);
                    }
                }
            },
        );
    }
    {
        let stop = stop.clone();
        let weak = w.as_weak();
        w.on_cancel(move || {
            if weak
                .upgrade()
                .is_some_and(|w| cancellation_allowed(w.get_busy(), w.get_action_pending()))
            {
                stop.store(true, Ordering::SeqCst);
            }
        });
    }

    {
        let weak = w.as_weak();
        w.on_clear_log(move || {
            if let Some(w) = weak.upgrade() {
                w.set_activity("Log limpo".into());
                w.set_events("Atividade limpa".into());
                w.set_chat_lines(Default::default());
            }
        });
    }
    Ok(App {
        w,
        #[cfg(any(windows, test))]
        accounts,
        stop,
        chat_stop,
        _timers: [_token_watch, roster_timer, timer],
    })
}

fn main() -> Result<()> {
    #[cfg(windows)]
    {
        let result = web_window::run();
        if let Err(ref error) = result {
            web_window::show_error(error);
        }
        return result;
    }
    #[cfg(not(windows))]
    {
        let app = init()?;
        app.w.run().map_err(|e| anyhow!("Interface: {e}"))
    }
}

#[test]
fn revocation_is_distinguished_from_remote_service_failure() {
    use reqwest::StatusCode;
    assert!(check_validation_status(StatusCode::OK).is_ok());
    assert!(check_validation_status(StatusCode::UNAUTHORIZED)
        .unwrap_err()
        .is::<InvalidTwitchSession>());
    assert!(!check_validation_status(StatusCode::SERVICE_UNAVAILABLE)
        .unwrap_err()
        .is::<InvalidTwitchSession>());
    let a = Twitch {
        scopes: vec![],
        id: "9".into(),
        client_id: "my-app".into(),
        token: "only-test".into(),
        login: "mod".into(),
    };
    assert!(validated_identity(&json!({"user_id":"9","client_id":"my-app"}), &a).is_ok());
    assert!(
        validated_identity(&json!({"user_id":"7","client_id":"my-app"}), &a)
            .unwrap_err()
            .is::<InvalidTwitchSession>()
    );
}

#[test]
fn confirmed_twitch_writes_cannot_be_cancelled_from_the_ui() {
    assert!(!cancellation_allowed(false, false));
    assert!(cancellation_allowed(true, false));
    assert!(!cancellation_allowed(true, true));
}

#[test]
fn eventsub_uses_streamer_channel_and_connected_moderator() {
    let a = Twitch {
        scopes: vec![],
        client_id: "demo".into(),
        token: "test".into(),
        id: "9".into(),
        login: "moderador".into(),
    };
    let channel = Channel {
        id: "71".into(),
        login: "streamer".into(),
    };
    let p = chat_subscription(&a, &channel, "mock-session");
    assert_eq!(p["condition"]["broadcaster_user_id"], "71");
    assert_eq!(p["condition"]["user_id"], "9");
}
#[test]
fn activation_reads_the_user_code_not_the_device_code() {
    let v = json!({"user_code":" TEST-123 ", "device_code":"dummy-private", "verification_uri":"https://www.twitch.tv/activate"});
    assert_eq!(activation_code(&v).unwrap(), "TEST-123");
    for invalid in [
        json!({}),
        json!({"user_code":""}),
        json!({"user_code":"x y"}),
        json!({"user_code":123}),
    ] {
        assert!(activation_code(&invalid).is_err());
    }
}

#[test]
fn queue_never_consumes_a_different_displayed_message() {
    let row = Review {
        id: "first".into(),
        user_id: "v".into(),
        name: "viewer".into(),
        text: "exemplo".into(),
        channel: "s".into(),
        created: Instant::now(),
        reason: "teste",
    };
    let q: Pending = Arc::new(Mutex::new([row].into()));
    assert!(take_current(&q, "different").is_none());
    assert!(take_current(&q, "").is_none());
    assert_eq!(take_current(&q, "first").unwrap().id, "first");
    assert!(take_current(&q, "first").is_none());
}

#[test]
fn render_panels() {
    use slint::platform::{
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        Platform, WindowAdapter,
    };
    use std::rc::Rc;
    struct Headless(Rc<MinimalSoftwareWindow>);
    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(self.0.clone())
        }
    }
    let adapter = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Headless(adapter.clone()))).unwrap();
    let w = MainWindow::new().unwrap();
    w.show().unwrap();
    #[cfg(windows)]
    {
        // Simulate a lost window surface after connecting the Twitch account.
        // The renderer keeps its cache, exactly as for a reused Win32 buffer.
        w.set_page(1);
        w.set_streamer_ready(true);
        w.set_streamer_account("Streamer".into());
        w.window().set_size(slint::PhysicalSize::new(1240, 790));
        slint::platform::update_timers_and_animations();
        let blank = slint::Rgb8Pixel::new(255, 0, 255);
        let mut surface = vec![blank; 1240 * 790];
        let repaint = |pixels: &mut [slint::Rgb8Pixel]| {
            w.window().request_redraw();
            assert!(adapter.draw_if_needed(|renderer| {
                renderer.render(pixels, 1240);
            }));
        };
        repaint(&mut surface);
        let expected = surface.clone();
        assert_ne!(expected[0], blank);
        surface.fill(blank);
        repaint(&mut surface);
        assert_eq!(
            surface[0], blank,
            "Partial redraw should reproduce the lost background"
        );
        windows_ui::invalidate(w.window());
        repaint(&mut surface);
        assert_eq!(
            surface
                .iter()
                .zip(&expected)
                .filter(|(a, b)| a != b)
                .count(),
            0
        );
        w.set_streamer_ready(false);
        w.set_streamer_account("Desconectado".into());
    }
    w.window().set_size(slint::PhysicalSize::new(900, 580));
    w.set_busy(true);
    show_activation(
        &w,
        activation_code(&json!({"user_code":"TEST-123"})).unwrap(),
    );
    assert_eq!(w.get_page(), 1);
    assert_eq!(w.get_auth_code(), "TEST-123");
    slint::platform::update_timers_and_animations();
    let activation = w.window().take_snapshot().unwrap();
    if std::env::var_os("DOT_UI_PREVIEW").is_some() {
        std::fs::write("target/activation-preview.rgba", activation.as_bytes()).unwrap();
    }
    w.set_busy(false);
    w.set_auth_code("—".into());
    let demo_account = Twitch {
        scopes: vec![],
        id: "71".into(),
        login: "minha_conta".into(),
        client_id: "fake-client".into(),
        token: "fake-token".into(),
    };
    let demo_channel = Channel {
        id: "87".into(),
        login: "canal_exemplo".into(),
    };
    let board: Shared = Arc::new(Mutex::new(Accounts {
        streamer: Some(demo_account),
        moderated: vec![demo_channel.clone()],
        ..Default::default()
    }));
    session::bind(
        &w,
        board.clone(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(Mutex::new(Default::default())),
    );
    // The welcome buttons select roles before any OAuth call.
    w.set_streamer_ready(false);
    w.set_page(0);
    w.invoke_choose_entry(1);
    assert_eq!(w.get_entry_role(), 1);
    assert_eq!(w.get_page(), 1);
    // An already-connected viewer can change the entry without reauthenticating.
    w.set_streamer_ready(true);
    w.set_page(0);
    w.invoke_choose_entry(2);
    assert_eq!(w.get_entry_role(), 2);
    assert_eq!(w.get_page(), 5);
    w.set_page(5);
    w.invoke_choose_session("99".into());
    assert!(board.lock().unwrap().target.is_none());
    w.invoke_choose_session("".into());
    assert!(w.get_target_own());
    assert_eq!(w.get_target_login(), "minha_conta");
    w.set_page(5);
    w.set_manual_actions(true);
    w.set_chat_active(true);
    w.invoke_choose_session("87".into());
    assert_eq!(w.get_target_login(), "minha_conta");
    w.set_chat_active(false);
    w.invoke_choose_session("87".into());
    assert_eq!(w.get_target_login(), "canal_exemplo");
    assert!(!w.get_target_own());
    assert!(!w.get_manual_actions());
    let dummy_queue: Pending = Arc::new(Mutex::new(Default::default()));
    let stop = AtomicBool::new(false);
    disconnect(&w, &board, &dummy_queue, &stop);
    assert!(stop.load(Ordering::SeqCst));
    assert!(board.lock().unwrap().streamer.is_none());
    assert!(board.lock().unwrap().target.is_none());
    assert!(!w.get_streamer_ready());
    assert!(w.get_target_login().is_empty());
    for (width, height) in [(1240, 790), (900, 580)] {
        w.window().set_size(slint::PhysicalSize::new(width, height));
        slint::platform::update_timers_and_animations();
        for page in [0, 1, 2, 3, 4, 5, 6] {
            w.set_page(page);
            let pixels = w.window().take_snapshot().unwrap();
            assert_eq!((pixels.width(), pixels.height()), (width, height));
            if std::env::var_os("DOT_UI_PREVIEW").is_some() {
                std::fs::write(
                    format!("target/panel-{page}-{width}.rgba"),
                    pixels.as_bytes(),
                )
                .unwrap();
            }
        }
    }
    if std::env::var_os("DOT_UI_PREVIEW").is_some() {
        w.set_page(4);
        w.window().set_size(slint::PhysicalSize::new(1240, 790));
        let row = BanRow {
            user_id: "71".into(),
            name: "leo_exemplo".into(),
            reason: "Mensagens repetidas.".into(),
            kind: "Timeout ativo".into(),
            expiry: "2027-01-01 17:00:00 UTC".into(),
            moderator: "@mod_exemplo".into(),
        };
        w.set_banned(slint::ModelRc::from(&[row.clone()][..]));
        w.set_ban_pick(row);
        w.set_bans_status("Demonstração · dados fictícios".into());
        w.set_status("Prévia: nenhuma ação será enviada.".into());
        slint::platform::update_timers_and_animations();
        let snapshot = w.window().take_snapshot().unwrap();
        std::fs::write("target/guardian-mod-banidos-demo.rgba", snapshot.as_bytes()).unwrap();
    }
    if std::env::var_os("DOT_UI_PREVIEW").is_some() {
        w.set_page(2);
        w.window().set_size(slint::PhysicalSize::new(1240, 790));
        w.set_roster_status("Demonstração com nomes fictícios.".into());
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
        chat_line_event(
            &w,
            "leo_exemplo",
            "Boa noite, pessoal!",
            "2",
            "demo-2",
            false,
        );
        chat_line_event(&w, "ana_exemplo", "Qual jogo é esse?", "1", "demo-1", false);
        w.set_selected_user("1".into());
        w.set_selected_name("ana_exemplo".into());
        w.set_selected_message("demo-1".into());
        w.set_selected_text("Qual jogo é esse?".into());
        slint::platform::update_timers_and_animations();
        let pixels = w.window().take_snapshot().unwrap();
        std::fs::write("target/guardian-mod-painel-demo.rgba", pixels.as_bytes()).unwrap();
        w.set_chat_lines(Default::default());
        w.set_page(3);
        w.window().set_size(slint::PhysicalSize::new(900, 580));
    }
    w.set_chat_active(true);
    w.set_chat_state("Online".into());
    w.set_review_ready(true);
    w.set_review_text("Viewer: mensagem em revisão".into());
    w.set_streamer_ready(true);
    w.set_streamer_account("Streamer".into());
    chat_line(&w, "Viewer", "Boa noite!");
    chat_line(&w, "Outra pessoa", "Bem-vindo à live!");
    assert_eq!(w.get_chat_lines().row_count(), 2);
    assert_eq!(w.get_events(), "Nenhuma sessão selecionada.");
    let pixels = w.window().take_snapshot().unwrap();
    if std::env::var_os("DOT_UI_PREVIEW").is_some() {
        std::fs::write("target/panel-4-900.rgba", pixels.as_bytes()).unwrap();
    }
    for i in 0..150 {
        chat_line(&w, "Viewer", &i.to_string());
    }
    assert_eq!(w.get_chat_lines().row_count(), 50);
    assert_eq!(w.get_activity().lines().count(), 150);
    w.hide().unwrap();
}
