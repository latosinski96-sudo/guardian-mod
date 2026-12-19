use super::{Input, Plan};
use anyhow::{ensure, Context, Result};
use reqwest::Method;
use serde_json::json;

fn twitch_id(raw: &str) -> Result<&str> {
    ensure!(
        !raw.is_empty() && raw.len() <= 32 && raw.bytes().all(|b| b.is_ascii_digit()),
        "ID da Twitch inválido."
    );
    Ok(raw)
}

fn distinct_target<'a>(target: Option<&'a str>, actor: &str) -> Result<&'a str> {
    let id = twitch_id(target.context("Escolha um usuário da Twitch.")?)?;
    ensure!(id != actor, "Escolha outra conta da Twitch.");
    Ok(id)
}

fn checked_message(raw: &str, deny_commands: bool) -> Result<&str> {
    let value = raw.trim();
    // Twitch truncates whispers beyond 500 characters when the recipient has
    // never written back. Do not silently send a shortened message.
    ensure!(
        (1..=500).contains(&value.chars().count()),
        "A mensagem precisa ter entre 1 e 500 caracteres."
    );
    ensure!(
        !value.chars().any(char::is_control),
        "A mensagem não pode conter quebras de linha nem caracteres de controle."
    );
    if deny_commands {
        ensure!(
            !value.starts_with('/'),
            "Escolha o comando no catálogo, em vez de publicá-lo como mensagem."
        );
    }
    Ok(value)
}

fn reply_id(raw: &str) -> Result<&str> {
    let raw = raw.trim();
    ensure!(
        !raw.is_empty()
            && raw.len() <= 128
            && raw
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Selecione uma mensagem do chat para responder."
    );
    Ok(raw)
}

fn normalize_color(raw: &str) -> Result<String> {
    let raw = raw.trim();
    if let Some(digits) = raw.strip_prefix('#') {
        ensure!(
            digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()),
            "Use uma cor no formato #RRGGBB."
        );
        // The user token does not tell us if the account is allowed to use
        // custom colors. Twitch enforces its Turbo/Prime rule on this endpoint.
        return Ok(format!("#{}", digits.to_ascii_uppercase()));
    }
    let input = raw.to_ascii_lowercase();
    let normalized = input.replace(['-', ' '], "_");
    const COLORS: &[&str] = &[
        "blue",
        "blue_violet",
        "cadet_blue",
        "chocolate",
        "coral",
        "dodger_blue",
        "firebrick",
        "golden_rod",
        "green",
        "hot_pink",
        "orange_red",
        "red",
        "sea_green",
        "spring_green",
        "yellow_green",
    ];
    // The website displays BlueViolet and other CamelCase names; Helix takes
    // blue_violet. Accept either spelling without forwarding arbitrary values.
    COLORS
        .iter()
        .find(|name| **name == normalized || name.replace('_', "") == normalized)
        .map(|name| (*name).to_owned())
        .context("Escolha uma cor da Twitch. Hexadecimal exige Prime ou Turbo.")
}

pub(super) fn plan(
    op: &str,
    i: &Input,
    actor: &str,
    channel: &str,
    target: Option<&str>,
) -> Result<Option<Plan>> {
    let p =
        match op {
            "block" => {
                let mut p = Plan::new(Method::PUT, "users/blocks").q(
                    "target_user_id",
                    distinct_target(target, twitch_id(actor)?)?,
                );
                let reason = i.option.trim();
                if !reason.is_empty() {
                    ensure!(
                        matches!(reason, "harassment" | "spam" | "other"),
                        "Motivo do bloqueio inválido."
                    );
                    p = p.q("reason", reason);
                }
                let source = i.extra.trim();
                if !source.is_empty() {
                    ensure!(
                        matches!(source, "chat" | "whisper"),
                        "Origem do bloqueio inválida."
                    );
                    p = p.q("source_context", source);
                }
                p
            }
            "unblock" => Plan::new(Method::DELETE, "users/blocks").q(
                "target_user_id",
                distinct_target(target, twitch_id(actor)?)?,
            ),
            "blocks" => Plan::new(Method::GET, "users/blocks")
                .q("broadcaster_id", twitch_id(actor)?)
                .q("first", "100"),
            "color" => {
                let raw = if i.option.trim().is_empty() {
                    &i.text
                } else {
                    &i.option
                };
                Plan::new(Method::PUT, "chat/color")
                    .q("user_id", twitch_id(actor)?)
                    .q("color", normalize_color(raw)?)
            }
            "getcolor" => Plan::new(Method::GET, "chat/color")
                .q("user_id", twitch_id(target.unwrap_or(actor))?),
            "w" | "whisper" => Plan::new(Method::POST, "whispers")
                .q("from_user_id", twitch_id(actor)?)
                .q("to_user_id", distinct_target(target, actor)?)
                .json(json!({"message": checked_message(&i.text, false)?})),
            "say" | "reply" | "pintext" => {
                let mut body = json!({
                    "broadcaster_id": twitch_id(channel)?,
                    "sender_id": twitch_id(actor)?,
                    "message": checked_message(&i.text, true)?
                });
                if op == "reply" {
                    // The caller must derive this from the selected message in
                    // the active Twitch channel, not accept an arbitrary web ID.
                    body["reply_parent_message_id"] = json!(reply_id(&i.id)?);
                } else if op == "pintext" {
                    // Twitch pins newly sent messages for 20 minutes with this API.
                    body["pin"] = json!(true);
                }
                // Do not set for_source_only; Twitch rejects that field for user
                // access tokens. Shared Chat audience is governed by Twitch.
                Plan::new(Method::POST, "chat/messages").json(body)
            }
            "user" => Plan::new(Method::GET, "users").q(
                "id",
                twitch_id(target.context("Escolha a conta para consultar o perfil público.")?)?,
            ),
            "sharedstatus" => Plan::new(Method::GET, "shared_chat/session")
                .q("broadcaster_id", twitch_id(channel)?),
            "goals" => {
                ensure!(
                    actor == channel,
                    "A conta do dono é necessária para consultar as metas do canal."
                );
                Plan::new(Method::GET, "goals").q("broadcaster_id", twitch_id(actor)?)
            }
            // /me needs IRC. /goal (manage), /gift and /vote aren't equivalent
            // to documented Helix writes. Keep them in the catalog, not as raw chat.
            _ => return Ok(None),
        };
    Ok(Some(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_match_helix_spelling() {
        assert_eq!(normalize_color("DodgerBlue").unwrap(), "dodger_blue");
        assert_eq!(normalize_color("blue-violet").unwrap(), "blue_violet");
        assert_eq!(normalize_color("#9146ff").unwrap(), "#9146FF");
        assert!(normalize_color("#fff").is_err());
        assert!(normalize_color("magenta").is_err());
    }

    #[test]
    fn private_and_public_messages_are_validated() {
        assert_eq!(checked_message("  Oi!  ", true).unwrap(), "Oi!");
        assert!(checked_message("/raid outra_live", true).is_err());
        assert!(checked_message("\n", false).is_err());
        assert!(checked_message(&"ó".repeat(500), false).is_ok());
        assert!(checked_message(&"ó".repeat(501), false).is_err());
        assert!(distinct_target(Some("1234"), "1234").is_err());
        assert!(reply_id("").is_err());
        assert!(reply_id("12345678-1234-1234-1234-123456abcdef").is_ok());
    }
}
