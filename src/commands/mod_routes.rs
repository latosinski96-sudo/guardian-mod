//! Request construction for the documented Twitch Helix moderation operations.
//! The caller binds actor, channel and opaque entity IDs to the active session
//! before constructing any request. In particular, decisions for AutoMod and
//! unban requests must never trust a free-form ID entered in the WebView.
use super::{Input, Plan};
use anyhow::{bail, ensure, Context, Result};
use reqwest::Method;
use serde_json::{json, Value};

const BANS: &str = "moderation/bans";
const MESSAGES: &str = "moderation/chat";
const SETTINGS: &str = "chat/settings";
const SHIELD: &str = "moderation/shield_mode";
const AUTOMOD_SETTINGS: &str = "moderation/automod/settings";
const TERMS: &str = "moderation/blocked_terms";
const SUSPICIOUS: &str = "moderation/suspicious_users";
const APPEALS: &str = "moderation/unban_requests";
const PINS: &str = "chat/pins";

fn text<'a>(s: &'a str, min: usize, field: &str) -> Result<&'a str> {
    let s = s.trim();
    ensure!(
        (min..=500).contains(&s.chars().count()),
        "{field}: informe de {min} a 500 caracteres."
    );
    ensure!(
        !s.chars().any(char::is_control),
        "{field}: contém caracteres de controle."
    );
    Ok(s)
}

fn opaque(id: &str) -> Result<&str> {
    ensure!(
        !id.is_empty()
            && id.len() <= 160
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
        "Selecione um item válido da Twitch."
    );
    Ok(id)
}

fn user<'a>(target: Option<&'a str>, actor: &str, channel: &str) -> Result<&'a str> {
    let id = target.context("Selecione uma conta Twitch válida.")?;
    ensure!(
        !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_digit()),
        "ID de conta inválido."
    );
    ensure!(
        id != channel && id != actor,
        "A conta do canal e a conta conectada estão protegidas."
    );
    Ok(id)
}

fn number(i: &Input, default: Option<u32>, min: u32, max: u32, field: &str) -> Result<u32> {
    let n = i
        .number
        .or(default)
        .with_context(|| format!("Informe {field}."))?;
    ensure!(
        (min..=max).contains(&n),
        "{field}: informe um valor de {min} a {max}."
    );
    Ok(n)
}

pub(super) fn plan(
    op: &str,
    i: &Input,
    actor: &str,
    channel: &str,
    target: Option<&str>,
) -> Result<Option<Plan>> {
    let mod_req = |method, path| {
        Plan::new(method, path)
            .q("broadcaster_id", channel)
            .q("moderator_id", actor)
    };
    let get = |path| mod_req(Method::GET, path);
    let patch_settings = |payload: Value| mod_req(Method::PATCH, SETTINGS).json(payload);
    let result = match op {
        "warn" => mod_req(Method::POST, "moderation/warnings").json(json!({
            "data": {"user_id": user(target, actor, channel)?, "reason": text(&i.text, 1, "Motivo")?}
        })),
        "timeout" | "ban" => {
            let mut data = json!({"user_id":user(target, actor, channel)?});
            if op == "timeout" {
                data["duration"] = number(i, None, 1, 1_209_600, "Duração em segundos")?.into();
            }
            let reason = text(&i.text, 0, "Motivo")?;
            if !reason.is_empty() {
                data["reason"] = reason.into();
            }
            mod_req(Method::POST, BANS).json(json!({"data":data}))
        }
        "unban" => mod_req(Method::DELETE, BANS).q("user_id", user(target, actor, channel)?),
        "delete" => mod_req(Method::DELETE, MESSAGES).q("message_id", opaque(&i.id)?),
        "clear" => mod_req(Method::DELETE, MESSAGES),
        "chatsettings" => get(SETTINGS),
        "slow" => patch_settings(json!({"slow_mode":true,"slow_mode_wait_time":number(i, Some(30), 3, 120, "Intervalo em segundos")?})),
        "slowoff" => patch_settings(json!({"slow_mode":false})),
        "followers" => patch_settings(json!({"follower_mode":true,"follower_mode_duration":number(i, Some(0), 0, 129_600, "Tempo mínimo como seguidor em minutos")?})),
        "followersoff" => patch_settings(json!({"follower_mode":false})),
        "subscribers" | "subscribersoff" => patch_settings(json!({"subscriber_mode":op=="subscribers"})),
        "emoteonly" | "emoteonlyoff" => patch_settings(json!({"emote_mode":op=="emoteonly"})),
        "uniquechat" | "uniquechatoff" => patch_settings(json!({"unique_chat_mode":op=="uniquechat"})),
        "delay" => {
            let seconds = number(i, Some(2), 2, 6, "Atraso em segundos")?;
            ensure!(matches!(seconds,2|4|6), "Escolha um atraso de 2, 4 ou 6 segundos.");
            patch_settings(json!({"non_moderator_chat_delay":true,"non_moderator_chat_delay_duration":seconds}))
        }
        "delayoff" => patch_settings(json!({"non_moderator_chat_delay":false})),
        "shieldstatus" => get(SHIELD),
        "shield" | "shieldoff" => mod_req(Method::PUT, SHIELD).json(json!({"is_active":op=="shield"})),
        "automod" => get(AUTOMOD_SETTINGS),
        "automodlevel" => mod_req(Method::PUT, AUTOMOD_SETTINGS).json(json!({"overall_level":number(i,None,0,4,"Nível geral")?})),
        "allowautomod" | "denyautomod" => Plan::new(Method::POST, "moderation/automod/message").json(json!({
            "user_id":actor,"msg_id":opaque(&i.id)?,"action":if op=="allowautomod" {"ALLOW"} else {"DENY"}
        })),
        "terms" => get(TERMS).q("first","100"),
        "addterm" => {
            let term = text(&i.text, 2, "Termo bloqueado")?;
            let wildcard = term.contains('*');
            let count = term.chars().filter(|ch| !ch.is_whitespace() && *ch != '*').count();
            ensure!(count >= if wildcard {3} else {2}, "O termo é curto demais para o filtro da Twitch.");
            ensure!(term.split_whitespace().all(|word| !word.trim_matches('*').contains('*')),
                "O curinga * só pode ficar nas pontas de uma palavra.");
            mod_req(Method::POST, TERMS).json(json!({"text":term}))
        }
        "removeterm" => mod_req(Method::DELETE, TERMS).q("id", opaque(&i.id)?),
        "monitor" | "restrict" => mod_req(Method::POST, SUSPICIOUS).json(json!({
            "user_id":user(target,actor,channel)?,"status":if op=="monitor" {"ACTIVE_MONITORING"} else {"RESTRICTED"}
        })),
        "unrestrict" => mod_req(Method::DELETE, SUSPICIOUS).q("user_id", user(target, actor, channel)?),
        "unbanrequests" => {
            let status = match i.option.as_str() {
                "" => "pending",
                s @ ("pending"|"approved"|"denied"|"acknowledged"|"canceled") => s,
                _ => bail!("Selecione um status válido de pedido de desbanimento."),
            };
            get(APPEALS).q("status", status).q("first","100")
        }
        "approveunban" | "denyunban" => {
            let req = mod_req(Method::PATCH, APPEALS).q("unban_request_id",opaque(&i.id)?)
                .q("status",if op=="approveunban" {"approved"} else {"denied"});
            let reason = text(&i.text,0,"Resposta")?;
            if reason.is_empty() { req } else { req.q("resolution_text",reason) }
        }
        "pins" => get(PINS),
        "pin" | "updatepin" => {
            let req = mod_req(if op=="pin" { Method::PUT } else { Method::PATCH }, PINS)
                .q("message_id", opaque(&i.id)?);
            if i.number.is_some() {
                req.q("duration_seconds",number(i,None,30,1800,"Duração da fixação em segundos")?.to_string())
            } else {
                req
            }
        }
        "unpin" => mod_req(Method::DELETE, PINS).q("message_id",opaque(&i.id)?),
        _ => return Ok(None),
    };
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(t: &str, n: Option<u32>, id: &str) -> Input {
        Input {
            target: String::new(),
            text: t.into(),
            number: n,
            option: String::new(),
            id: id.into(),
            extra: String::new(),
        }
    }
    #[test]
    fn invalid_delete_does_not_become_clear() {
        assert!(plan("delete", &input("", None, ""), "123", "456", None).is_err());
        assert!(plan("delete", &input("", None, "?x=1"), "123", "456", None).is_err());
        assert!(plan("clear", &input("", None, ""), "123", "456", None)
            .unwrap()
            .is_some());
    }
    #[test]
    fn timeout_checks_duration_target_and_reason() {
        assert!(plan("timeout", &input("", Some(0), ""), "12", "34", Some("56")).is_err());
        assert!(plan(
            "timeout",
            &input("", Some(1_209_601), ""),
            "12",
            "34",
            Some("56")
        )
        .is_err());
        assert!(plan("timeout", &input("", Some(1), ""), "12", "34", Some("12")).is_err());
        assert!(plan("timeout", &input("", Some(1), ""), "12", "34", Some("34")).is_err());
        assert!(plan(
            "timeout",
            &input("Teste", Some(1_209_600), ""),
            "12",
            "34",
            Some("56")
        )
        .unwrap()
        .is_some());
    }
    #[test]
    fn checks_bounds_and_requires_explicit_known_pending_ids() {
        assert!(plan("warn", &input("", None, ""), "12", "34", Some("56")).is_err());
        assert!(plan(
            "warn",
            &input(&"é".repeat(500), None, ""),
            "12",
            "34",
            Some("56")
        )
        .unwrap()
        .is_some());
        assert!(plan(
            "warn",
            &input(&"é".repeat(501), None, ""),
            "12",
            "34",
            Some("56")
        )
        .is_err());
        assert!(plan("allowautomod", &input("", None, ""), "12", "34", None).is_err());
        assert!(plan("approveunban", &input("", None, ""), "12", "34", None).is_err());
        assert!(plan("delay", &input("", Some(3), ""), "12", "34", None).is_err());
        assert!(plan("pin", &input("", Some(1801), "abc"), "12", "34", None).is_err());
        assert!(plan("unknown", &input("", None, ""), "12", "34", None)
            .unwrap()
            .is_none());
    }
}
