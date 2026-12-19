use crate::{anyhow, bail, json, Channel, Client, MainWindow, Result, Shared, Twitch, Value};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use slint::Model;
use std::sync::{atomic::AtomicBool, Arc};
use std::time::Instant;

mod broadcast;
mod catalog;
mod mod_routes;
mod personal;
use catalog::{catalog, Spec};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    pub target: String,
    pub text: String,
    pub number: Option<u32>,
    pub option: String,
    pub id: String,
    pub extra: String,
}

#[derive(Debug)]
pub(super) struct Plan {
    method: Method,
    path: &'static str,
    query: Vec<(&'static str, String)>,
    body: Option<Value>,
}
impl Plan {
    pub(super) fn new(method: Method, path: &'static str) -> Self {
        Self {
            method,
            path,
            query: vec![],
            body: None,
        }
    }
    pub(super) fn q(mut self, k: &'static str, v: impl Into<String>) -> Self {
        self.query.push((k, v.into()));
        self
    }
    pub(super) fn json(mut self, v: Value) -> Self {
        self.body = Some(v);
        self
    }
}

pub fn scopes(packs: u32, role: i32) -> String {
    let mut s: Vec<&str> = crate::SESSION_SCOPE.split_whitespace().collect();
    for c in catalog() {
        if c.pack != 0
            && packs & c.pack == c.pack
            && (!c.owner || role == 1)
            && !c.scope.is_empty()
            && !s.contains(&c.scope)
        {
            s.push(c.scope);
        }
    }
    s.join(" ")
}

fn plan(op: &str, i: &Input, actor: &str, channel: &str, target: Option<&str>) -> Result<Plan> {
    if let Some(p) = mod_routes::plan(op, i, actor, channel, target)? {
        return Ok(p);
    }
    if let Some(p) = broadcast::plan(op, i, actor, channel, target)? {
        return Ok(p);
    }
    if let Some(p) = personal::plan(op, i, actor, channel, target)? {
        return Ok(p);
    }
    bail!("Comando sem rota pública no Guardian Mod")
}
pub struct Engine {
    accounts: Shared,
    stop: Arc<AtomicBool>,
    intent: Option<Intent>,
    nonce: u32,
    demo: bool,
}
#[derive(Clone)]
struct Intent {
    spec: Spec,
    input: Input,
    ticket: u32,
    account_id: String,
    channel_id: String,
    channel_login: String,
    target_line: String,
    created: Instant,
    demo: bool,
}
#[derive(Clone, Copy)]
enum Screen<'a> {
    Native(&'a Twitch, &'a Channel),
    Demo,
}
fn lookup(op: &str) -> Option<Spec> {
    catalog().iter().find(|x| x.op == op).copied()
}
fn nick(v: &str) -> Result<String> {
    crate::session::normalize_login(v)
        .ok_or_else(|| anyhow!("Informe o login exato da Twitch, sem links."))
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 110
        && s.bytes()
            .all(|x| x.is_ascii_alphanumeric() || matches!(x, b'-' | b'_'))
}
fn set_result(w: &MainWindow, text: &str, v: Value) {
    w.set_command_result(json!({"message":text,"data":v}).to_string().into());
}
impl Engine {
    pub fn new(accounts: Shared, stop: Arc<AtomicBool>) -> Self {
        Self {
            accounts,
            stop,
            intent: None,
            nonce: 0,
            demo: false,
        }
    }
    pub fn invalidate_intent(&mut self) {
        self.intent = None;
    }
    pub fn page_changed(&mut self, w: &MainWindow) {
        self.invalidate_intent();
        self.demo = false;
        w.set_command_result("".into());
        w.set_command_items("".into());
    }
    pub fn set_demo(&mut self, w: &MainWindow, enabled: bool) {
        if w.get_page() == 7 && !w.get_busy() {
            self.invalidate_intent();
            self.demo = enabled;
            w.set_command_items("".into());
            set_result(
                w,
                if enabled {
                    "Simulação ativa. Nenhuma ação vai à Twitch."
                } else {
                    "Simulação desligada."
                },
                Value::Null,
            );
        }
    }
    fn real(&self, w: &MainWindow, spec: Spec) -> Result<(Twitch, Channel)> {
        let (actor, channel) = self.accounts.lock().unwrap().session().ok_or_else(|| {
            anyhow!("Conecte a Twitch e selecione um canal, ou ative a simulação.")
        })?;
        if !w.get_streamer_ready()
            || w.get_target_login() != channel.login.as_str()
            || w.get_streamer_account() != actor.login.as_str()
        {
            bail!("A sessão mudou. Selecione o canal novamente.");
        }
        if spec.owner && channel.id != actor.id {
            bail!("Use a sessão Meu canal (Streamer).");
        }
        if spec.write && !w.get_manual_actions() {
            bail!("Habilite ações manuais em Conexão antes de executar.");
        }
        if !spec.scope.is_empty() && !actor.scopes.iter().any(|s| s == spec.scope) {
            bail!("Permissão ausente. Reconecte a conta marcando o pacote correspondente.");
        }
        Ok((actor, channel))
    }
    pub fn stage(&mut self, w: &MainWindow, op: &str, i: Input) {
        self.intent = None;
        if w.get_page() != 7 || w.get_busy() {
            return;
        }
        if let Err(e) = self.prepare(w, op, i) {
            set_result(w, &e.to_string(), Value::Null)
        }
    }
    fn prepare(&mut self, w: &MainWindow, op: &str, mut i: Input) -> Result<()> {
        let spec = lookup(op)
            .filter(|x| x.mode == "api")
            .ok_or_else(|| anyhow!("Esse comando só está disponível na Twitch."))?;
        let fmt_id = |s: &str| !s.is_empty() && valid_id(s);
        if i.target.len() > 128
            || i.text.len() > 2200
            || i.extra.len() > 2048
            || i.option.len() > 128
            || i.id.len() > 110
        {
            bail!("Dados do comando muito longos.");
        }
        if spec.fields.contains("target") {
            i.target = nick(&i.target)?;
        } else {
            i.target.clear();
        }
        if spec.fields.contains("selected") {
            i.id = if self.demo && w.get_selected_message().is_empty() {
                "demo-message-1".into()
            } else {
                w.get_selected_message().to_string()
            };
            if !self.demo
                && (!w.get_chat_active()
                    || w.get_chat_state() != "Online"
                    || !w
                        .get_chat_lines()
                        .iter()
                        .any(|m| m.message_id == i.id.as_str() && !m.protected))
            {
                bail!("Selecione uma mensagem recente e não protegida no Painel.");
            }
            if !fmt_id(&i.id) {
                bail!("Seleção de mensagem inválida.");
            }
        } else if !spec.fields.contains("id") {
            i.id.clear();
        } else if !i.id.is_empty() && !fmt_id(&i.id) {
            bail!("ID inválido. Use o ID exibido na consulta correspondente.");
        }
        if !spec.fields.contains("text") {
            i.text.clear();
        }
        if !spec.fields.contains("number") {
            i.number = None;
        }
        if !spec.fields.contains("option") {
            i.option.clear();
        }
        if !spec.fields.contains("extra") {
            i.extra.clear();
        }
        let real = if self.demo {
            None
        } else {
            Some(self.real(w, spec)?)
        };
        let view = real
            .as_ref()
            .map(|(a, c)| Screen::Native(a, c))
            .unwrap_or(Screen::Demo);
        let (actor, channel, login) = match view {
            Screen::Native(a, c) => (a.id.clone(), c.id.clone(), c.login.clone()),
            Screen::Demo => ("9002".into(), "9002".into(), "canal_exemplo".into()),
        };
        if spec.op == "held" {
            let data = if self.demo {
                json!([{"id":"demo-item-1","login":"pessoa_exemplo","text":"Mensagem simulada"}])
            } else {
                held_items(w)
            };
            set_result(w, "Mensagens retidas durante a sessão atual.", data);
            return Ok(());
        }
        if !self.demo {
            trusted_id(w, spec, &i, &channel)?;
        }
        // Run the actual field validation before allowing confirmation. The real target is resolved again from the exact login at dispatch.
        plan(
            op,
            &i,
            &actor,
            &channel,
            (!i.target.is_empty()).then_some("9003"),
        )?;
        let target_line = describe(spec, &i);
        if !spec.write {
            if let Some(pair) = real {
                self.execute(w, spec, i, pair);
            } else {
                set_result(
                    w,
                    "Demonstração: consulta simulada.",
                    json!([{"id":"demo-item-1","status":"exemplo"}]),
                );
            }
            return Ok(());
        }
        self.nonce = self.nonce.wrapping_add(1);
        self.intent = Some(Intent {
            spec,
            input: i,
            ticket: self.nonce,
            account_id: actor,
            channel_id: channel,
            channel_login: login,
            target_line,
            created: Instant::now(),
            demo: self.demo,
        });
        Ok(())
    }
    fn current(&self, w: &MainWindow, i: &Intent) -> bool {
        if w.get_page() != 7
            || w.get_busy()
            || self.demo != i.demo
            || i.created.elapsed().as_secs() >= 40
        {
            return false;
        }
        if i.spec.fields.contains("selected")
            && !self.demo
            && w.get_selected_message() != i.input.id.as_str()
        {
            return false;
        }
        i.demo
            || self.real(w, i.spec).is_ok_and(|(a, c)| {
                a.id == i.account_id
                    && c.id == i.channel_id
                    && trusted_id(w, i.spec, &i.input, &c.id).is_ok()
            })
    }
    pub fn confirm(&mut self, w: &MainWindow, ticket: u32) {
        let Some(intent) = self
            .intent
            .take()
            .filter(|i| i.ticket == ticket && self.current(w, i))
        else {
            return;
        };
        if intent.demo {
            set_result(
                w,
                &format!(
                    "Simulação de {} concluída. Nada foi enviado à Twitch.",
                    intent.spec.label
                ),
                Value::Null,
            );
        } else if let Ok(pair) = self.real(w, intent.spec) {
            self.execute(w, intent.spec, intent.input, pair);
        }
    }
    fn execute(&self, w: &MainWindow, spec: Spec, i: Input, (actor, channel): (Twitch, Channel)) {
        w.set_command_result("".into());
        let f = move |ui: crate::Ui| -> crate::TaskFuture {
            Box::pin(async move {
                let http = crate::client()?;
                crate::validate(&http, &actor).await?;
                let t = if i.target.is_empty() {
                    None
                } else {
                    Some(crate::session::resolve(&http, &actor, &i.target).await?)
                };
                if matches!(
                    spec.op,
                    "warn" | "timeout" | "ban" | "monitor" | "restrict" | "unrestrict"
                ) && t
                    .as_ref()
                    .is_some_and(|t| t.id == actor.id || t.id == channel.id)
                {
                    bail!("Conta protegida.");
                }
                if matches!(spec.op, "raid" | "shoutout")
                    && t.as_ref().is_some_and(|t| t.id == channel.id)
                {
                    bail!("Selecione outro canal.");
                }
                let p = plan(
                    spec.op,
                    &i,
                    &actor.id,
                    &channel.id,
                    t.as_ref().map(|t| t.id.as_str()),
                )?;
                let (msg, result) = send(&http, &actor, spec, p).await?;
                let provenance = match spec.op {
                    "unbanrequests" => Some("appeal"),
                    "terms" => Some("term"),
                    "pins" => Some("pin"),
                    _ => None,
                };
                let cache =
                    provenance.map(|kind| json!({"kind":kind,"channel":channel.id,"items":result}));
                let held_id = matches!(spec.op, "allowautomod" | "denyautomod").then_some(i.id);

                ui.update(move |w| {
                    if w.get_target_login() == channel.login.as_str() && w.get_page() == 7 {
                        set_result(&w, &msg, result);
                        if let Some(v) = cache {
                            w.set_command_items(v.to_string().into());
                        }
                        if let Some(id) = held_id {
                            held_event(&w, &json!({"message_id":id}), false);
                        }
                        if spec.write {
                            w.set_command_items("".into());
                        }
                    }
                });
                Ok(())
            })
        };
        if spec.write {
            crate::mutation_task(w, self.stop.clone(), f);
        } else {
            crate::task(w, self.stop.clone(), f);
        }
    }
    pub fn snapshot(&mut self, w: &MainWindow) -> Value {
        if self.intent.as_ref().is_some_and(|i| !self.current(w, i)) {
            self.intent = None;
        }
        let actor_scopes = self
            .accounts
            .lock()
            .unwrap()
            .streamer
            .as_ref()
            .map(|a| a.scopes.clone())
            .unwrap_or_default();
        json!({
          "demo":self.demo,
          "items":catalog(),
          "scopes":actor_scopes,
          "selection":w.get_selected_message().as_str(),
          "held":held_items(w),
          "result":serde_json::from_str::<Value>(w.get_command_result().as_str()).unwrap_or(Value::Null),
          "intent":self.intent.as_ref().map(|i|json!({"ticket":i.ticket,"target":i.target_line,"label":i.spec.label,"channel":i.channel_login,"demo":i.demo}))
        })
    }
}
fn describe(spec: Spec, i: &Input) -> String {
    let mut fields = vec![];
    if !i.target.is_empty() {
        fields.push(format!("Destino: @{}", i.target))
    }
    if !i.id.is_empty() {
        fields.push(format!("ID: {}", i.id))
    }
    if let Some(n) = i.number {
        fields.push(format!("{}: {n}", spec.number_label))
    }
    if !i.option.is_empty() {
        fields.push(format!("Opção: {}", i.option))
    }
    if !i.text.is_empty() {
        fields.push(i.text.clone())
    }
    if !i.extra.is_empty() {
        fields.push(i.extra.clone())
    }
    if matches!(spec.op, "announce" | "say" | "reply" | "pintext") {
        fields.push(
            "Com Chat Compartilhado ativo, o anúncio pode aparecer nos canais participantes."
                .into(),
        );
    }
    if spec.op == "clear" {
        fields.push(
            "Isso remove as mensagens visíveis do chat na Twitch. Não é uma limpeza apenas local."
                .into(),
        );
    }
    if spec.op == "raid" {
        fields.push("A Twitch inicia uma contagem de até 90 segundos e pode enviar seus espectadores automaticamente.".into());
    }
    if spec.op == "unban" {
        fields.push("Isso levanta a punição diretamente, não apenas revisa um pedido.".into());
    }
    if fields.is_empty() {
        spec.description.to_string()
    } else {
        fields.join("\n")
    }
}
async fn send(http: &Client, a: &Twitch, spec: Spec, p: Plan) -> Result<(String, Value)> {
    let mut rq = crate::helix(
        http.request(p.method, format!("https://api.twitch.tv/helix/{}", p.path)),
        a,
    )
    .query(&p.query);
    if let Some(b) = p.body {
        rq = rq.json(&b);
    }
    let res = rq.send().await.map_err(|_| {
        anyhow!(if spec.write {
            "Sem confirmação da Twitch. Confira o canal antes de tentar de novo."
        } else {
            "A Twitch não respondeu à consulta."
        })
    })?;
    let status = res.status();
    if !status.is_success() {
        let why = match status.as_u16() {
            401 => "verifique as permissões autorizadas e reconecte se necessário",
            403 => "seu cargo, o canal ou a conta não permitem esta ação",
            404 => "o item, canal ou usuário não está disponível",
            409 => "a ação conflita com o estado atual do canal",
            429 => "limite ou intervalo da Twitch; aguarde antes de tentar de novo",
            500..=599 if spec.write => {
                "resultado não confirmado; verifique na Twitch antes de repetir"
            }
            _ => "a Twitch recusou esta ação; confira os dados e o estado do canal",
        };
        bail!("Twitch HTTP {}: {}.", status.as_u16(), why)
    }
    if status.as_u16() == 204 {
        return Ok((
            (if spec.op == "w" {
                "Pedido de sussurro aceito. A Twitch não confirma a entrega ao destinatário."
            } else if spec.op == "shoutout" {
                "Shoutout aceito pela Twitch."
            } else {
                "Ação aceita pela Twitch."
            })
            .into(),
            Value::Null,
        ));
    }
    let v: Value = res
        .json()
        .await
        .map_err(|_| anyhow!("A Twitch respondeu, mas não foi possível ler o resultado."))?;
    if matches!(spec.op, "say" | "reply" | "pintext")
        && v["data"]
            .as_array()
            .is_none_or(|a| a.first().is_none_or(|x| x["is_sent"] != true))
    {
        bail!("A Twitch aceitou o pedido, mas não publicou a mensagem.");
    }
    let note = if spec.op == "raid" {
        "Raid iniciada: aguarde a contagem da Twitch. Isso não confirma que os espectadores já foram enviados."
    } else if spec.write {
        "Ação aceita pela Twitch."
    } else if v["pagination"]["cursor"]
        .as_str()
        .is_some_and(|s| !s.is_empty())
    {
        "Primeira página retornada pela Twitch (até 50 itens exibidos)."
    } else {
        "Consulta concluída na Twitch."
    };
    let data = v.get("data").cloned().unwrap_or(Value::Null);
    Ok((note.into(), summarize(data, 0)))
}
fn summarize(v: Value, depth: usize) -> Value {
    if depth > 5 {
        return Value::Null;
    }
    match v {
        Value::Array(xs) => Value::Array(
            xs.into_iter()
                .take(50)
                .map(|a| summarize(a, depth + 1))
                .collect(),
        ),
        Value::Object(xs) => Value::Object(
            xs.into_iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "email"
                            | "token"
                            | "access_token"
                            | "refresh_token"
                            | "profile_image_url"
                            | "offline_image_url"
                    )
                })
                .take(28)
                .map(|(k, a)| (k, summarize(a, depth + 1)))
                .collect(),
        ),
        Value::String(s) => Value::String(s.chars().take(520).collect()),
        x => x,
    }
}

fn held_items(w: &MainWindow) -> Value {
    let now = epoch();
    let mut v = serde_json::from_str::<Vec<Value>>(w.get_held_items().as_str()).unwrap_or_default();
    v.retain(|r| r["until"].as_u64().is_some_and(|t| t > now));
    Value::Array(v)
}
fn epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub(crate) fn held_event(w: &MainWindow, e: &Value, add: bool) {
    let Some(id) = e["message_id"].as_str().filter(|s| valid_id(s)) else {
        return;
    };
    let Value::Array(mut q) = held_items(w) else {
        return;
    };
    q.retain(|x| x["id"].as_str() != Some(id));
    if add {
        q.insert(0,json!({"id":id,"login":e["user_login"].as_str().unwrap_or("").chars().take(25).collect::<String>(),
          "text":e["message"]["text"].as_str().unwrap_or("").chars().take(500).collect::<String>(),"until":epoch()+180}));
        q.truncate(40);
    }
    w.set_held_items(Value::Array(q).to_string().into());
}
fn trusted_id(w: &MainWindow, spec: Spec, i: &Input, channel: &str) -> Result<()> {
    let kind = match spec.op {
        "approveunban" | "denyunban" => "appeal",
        "removeterm" => "term",
        "unpin" | "updatepin" => "pin",
        "allowautomod" | "denyautomod" => {
            if !w.get_chat_active()
                || w.get_chat_state() != "Online"
                || !held_items(w)
                    .as_array()
                    .is_some_and(|q| q.iter().any(|r| r["id"] == i.id))
            {
                bail!("ID não está na fila ativa do AutoMod deste canal.");
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    let v = serde_json::from_str::<Value>(w.get_command_items().as_str()).unwrap_or_default();
    if v["kind"] != kind
        || v["channel"] != channel
        || !v["items"].as_array().is_some_and(|q| {
            q.iter().any(|r| match kind {
                "appeal" => r["id"] == i.id && r["status"] == "pending",
                "pin" => r["message_id"] == i.id || r["message"]["message_id"] == i.id,
                _ => r["id"] == i.id,
            })
        })
    {
        bail!("Consulte primeiro a lista correspondente do canal atual e use um ID retornado.")
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::{
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        Platform, WindowAdapter,
    };
    use std::rc::Rc;
    struct Headless;
    impl Platform for Headless {
        fn create_window_adapter(
            &self,
        ) -> std::result::Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }
    }

    #[test]
    fn opt_in_does_not_grant_owner_scopes_in_moderator_mode() {
        assert!(!scopes(0, 1).contains("shoutouts"));
        assert!(scopes(2, 2).contains("moderator:manage:shoutouts"));
        assert!(!scopes(15, 2).contains("channel:manage:raids"));
        assert!(scopes(8, 1).contains("channel:manage:raids"));
        assert!(!scopes(15, 1).contains("user:bot"));
    }

    #[test]
    fn catalog_actions_have_a_valid_native_plan_and_reads_do_not_mutate() {
        for s in catalog()
            .iter()
            .filter(|s| s.mode == "api" && s.op != "held")
        {
            let mut i = Input {
                target: "twitch_target".into(),
                text: "Teste".into(),
                number: Some(30),
                option: "".into(),
                id: "valid-id".into(),
                extra: "Sim\nNão".into(),
            };
            match s.op {
                "automodlevel" => i.number = Some(2),
                "delay" => i.number = Some(2),
                "color" => i.option = "blue".into(),
                "resolveprediction" => i.option = "winner-id".into(),
                _ => {}
            }
            if !s.fields.contains("target") {
                i.target.clear();
            }
            if !s.fields.contains("text") {
                i.text.clear();
            }
            if !s.fields.contains("extra") {
                i.extra.clear();
            }
            if !s.fields.contains("option") {
                i.option.clear();
            }
            if !s.fields.contains("number") {
                i.number = None;
            }
            if !s.fields.contains("id") && !s.fields.contains("selected") {
                i.id.clear();
            }
            let p =
                plan(s.op, &i, "10", "10", Some("30")).unwrap_or_else(|e| panic!("{}: {e}", s.op));
            assert_eq!(p.method != Method::GET, s.write, "{}", s.op);
            assert!(!p.path.starts_with('/') && !p.path.contains(':'));
            if s.op == "delete" {
                assert!(p
                    .query
                    .iter()
                    .any(|(k, v)| *k == "message_id" && v == "valid-id"));
            }
            if s.op == "clear" {
                assert!(!p.query.iter().any(|(k, _)| *k == "message_id"));
            }
        }
    }

    #[test]
    fn bridge_demo_never_dispatches_and_role_and_provenance_are_bound() {
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        let app = crate::init().unwrap();
        let w = &app.w;
        let mut bridge = crate::web_bridge::Bridge::with_engine(Engine::new(
            app.accounts.clone(),
            app.stop.clone(),
        ));
        w.set_page(7);
        assert!(bridge.handle(
            w,
            r#"{"op":"cmd_stage","command":"raid","input":{"target":"streamer"}} "#
        ));
        assert!(bridge.snapshot(w)["commands"]["intent"].is_null());
        bridge.handle(w, r#"{"op":"cmd_demo","enabled":true}"#);
        bridge.handle(
            w,
            r#"{"op":"cmd_stage","command":"raid","input":{"target":"@streamer"}}"#,
        );
        let data = bridge.snapshot(w);
        let ticket = data["commands"]["intent"]["ticket"].clone();
        assert!(ticket.is_number());
        assert_eq!(data["commands"]["intent"]["channel"], "canal_exemplo");
        assert_eq!(data["commands"]["intent"]["demo"], true);
        bridge.handle(w, &json!({"op":"cmd_commit","ticket":ticket}).to_string());
        assert!(bridge.snapshot(w)["commands"]["result"]["message"]
            .as_str()
            .unwrap()
            .contains("Nada foi enviado"));
        assert!(!w.get_busy() && !w.get_action_pending());

        let actor = Twitch {
            id: "10".into(),
            login: "rafinha".into(),
            client_id: "demo-client".into(),
            token: "dummy-test-token".into(),
            scopes: scopes(15, 1)
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
        };
        let mut shared = app.accounts.lock().unwrap();
        shared.streamer = Some(actor.clone());
        shared.target = Some(Channel {
            id: "20".into(),
            login: "canal_alheio".into(),
        });
        drop(shared);
        w.set_streamer_ready(true);
        w.set_streamer_account("rafinha".into());
        w.set_target_login("canal_alheio".into());
        w.set_manual_actions(true);
        bridge.handle(w, r#"{"op":"cmd_demo","enabled":false}"#);
        bridge.handle(
            w,
            r#"{"op":"cmd_stage","command":"raid","input":{"target":"destino"}}"#,
        );
        assert!(bridge.snapshot(w)["commands"]["intent"].is_null());
        bridge.handle(
            w,
            r#"{"op":"cmd_stage","command":"shoutout","input":{"target":"destino"}}"#,
        );
        let data = bridge.snapshot(w);
        let ticket = data["commands"]["intent"]["ticket"].clone();
        assert!(ticket.is_number());
        app.accounts.lock().unwrap().target = Some(Channel {
            id: "30".into(),
            login: "canal_trocado".into(),
        });
        w.set_target_login("canal_trocado".into());
        bridge.handle(w, &json!({"op":"cmd_commit","ticket":ticket}).to_string());
        assert!(!w.get_busy());
        assert!(bridge.snapshot(w)["commands"]["intent"].is_null());

        let req = Input {
            id: "item-1".into(),
            ..Default::default()
        };
        w.set_command_items(
            r#"{"kind":"appeal","channel":"20","items":[{"id":"item-1","status":"pending"}]}"#
                .into(),
        );
        assert!(trusted_id(w, lookup("approveunban").unwrap(), &req, "30").is_err());
        assert!(trusted_id(w, lookup("approveunban").unwrap(), &req, "20").is_ok());
        w.set_chat_active(true);
        w.set_chat_state("Online".into());
        assert!(trusted_id(w, lookup("allowautomod").unwrap(), &req, "30").is_err());
        held_event(
            w,
            &json!({"message_id":"item-1","user_login":"viewer","message":{"text":"teste"}}),
            true,
        );
        assert!(trusted_id(w, lookup("allowautomod").unwrap(), &req, "30").is_ok());
        held_event(w, &json!({"message_id":"item-1"}), false);
        assert!(trusted_id(w, lookup("allowautomod").unwrap(), &req, "30").is_err());

        if let Some(path) = std::env::var_os("GUARDIAN_CATALOG_FIXTURE") {
            std::fs::write(path, serde_json::to_vec(catalog()).unwrap()).unwrap();
        }
    }
}
