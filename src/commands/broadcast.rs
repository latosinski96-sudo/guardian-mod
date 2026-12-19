//! Official Helix routes for live production and channel roles.
//! This module only builds requests; authorization, confirmation and I/O are handled upstream.

use super::{Input, Plan};
use anyhow::{ensure, Context, Result};
use reqwest::Method;
use serde_json::{json, Value};

fn owner(actor: &str, channel: &str) -> Result<()> {
    ensure!(
        !actor.is_empty() && actor == channel,
        "A API da Twitch exige a conta do dono do canal para este comando."
    );
    Ok(())
}

fn target_user<'a>(target: Option<&'a str>, channel: &str) -> Result<&'a str> {
    let id = target.context("Selecione um usuário ou canal válido.")?;
    ensure!(
        (1..=25).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()),
        "ID de usuário inválido."
    );
    ensure!(id != channel, "O destino não pode ser o próprio canal.");
    Ok(id)
}

fn event_id(value: &str) -> Result<&str> {
    let value = value.trim();
    ensure!(
        (1..=100).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Escolha um ID válido na lista da Twitch."
    );
    Ok(value)
}

fn text_value<'a>(value: &'a str, name: &str, min: usize, max: usize) -> Result<&'a str> {
    let value = value.trim();
    ensure!(
        (min..=max).contains(&value.chars().count()),
        "{name} deve ter de {min} a {max} caracteres."
    );
    ensure!(
        !value.chars().any(char::is_control),
        "{name} não pode conter caracteres de controle."
    );
    Ok(value)
}

fn duration(value: Option<u32>, min: u32, max: u32) -> Result<u32> {
    let n = value.context("Informe a duração em segundos.")?;
    ensure!(
        (min..=max).contains(&n),
        "A duração deve ser de {min} a {max} segundos."
    );
    Ok(n)
}

fn choices(value: &str, max: usize) -> Result<Vec<Value>> {
    let choices: Vec<_> = value
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    ensure!(
        (2..=max).contains(&choices.len()),
        "Informe de 2 a {max} opções, uma por linha."
    );
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(choices.len());
    for title in choices {
        let title = text_value(title, "A opção", 1, 25)?;
        ensure!(
            seen.insert(title.to_lowercase()),
            "As opções precisam ser diferentes."
        );
        out.push(json!({ "title": title }));
    }
    Ok(out)
}

fn list(path: &'static str, channel: &str, first: &str, cursor: &str) -> Result<Plan> {
    let plan = Plan::new(Method::GET, path)
        .q("broadcaster_id", channel)
        .q("first", first);
    if cursor.trim().is_empty() {
        return Ok(plan);
    }
    let cursor = text_value(cursor, "O cursor", 1, 512)?;
    Ok(plan.q("after", cursor))
}

pub(super) fn plan(
    op: &str,
    i: &Input,
    actor: &str,
    channel: &str,
    target: Option<&str>,
) -> Result<Option<Plan>> {
    let plan = match op {
        "raid" => {
            owner(actor, channel)?;
            let to = target_user(target, channel)?;
            Plan::new(Method::POST, "raids")
                .q("from_broadcaster_id", channel)
                .q("to_broadcaster_id", to)
        }
        "unraid" => {
            owner(actor, channel)?;
            Plan::new(Method::DELETE, "raids").q("broadcaster_id", channel)
        }
        "shoutout" => {
            let to = target_user(target, channel)?;
            Plan::new(Method::POST, "chat/shoutouts")
                .q("from_broadcaster_id", channel)
                .q("to_broadcaster_id", to)
                .q("moderator_id", actor)
        }
        "announce" => {
            let color = match i.option.trim() {
                "" | "primary" => "primary",
                "blue" => "blue",
                "green" => "green",
                "orange" => "orange",
                "purple" => "purple",
                _ => anyhow::bail!("Escolha uma cor válida para o anúncio."),
            };
            let message = text_value(&i.text, "O anúncio", 1, 500)?;
            // A user access token cannot send a Shared Chat announcement only
            // to the source channel. Do not pass for_source_only.
            Plan::new(Method::POST, "chat/announcements")
                .q("broadcaster_id", channel)
                .q("moderator_id", actor)
                .json(json!({ "message": message, "color": color }))
        }
        "polls" => {
            owner(actor, channel)?;
            let plan = list("polls", channel, "20", &i.extra)?;
            if i.id.trim().is_empty() {
                plan
            } else {
                plan.q("id", event_id(&i.id)?)
            }
        }
        "poll" => {
            owner(actor, channel)?;
            let mut body = json!({
                "broadcaster_id": channel,
                "title": text_value(&i.text, "O título", 1, 60)?,
                "choices": choices(&i.extra, 5)?,
                "duration": duration(i.number, 15, 1800)?,
            });
            if !i.option.trim().is_empty() {
                let points = i
                    .option
                    .trim()
                    .parse::<u32>()
                    .context("Informe um custo inteiro em pontos.")?;
                ensure!(
                    (1..=1_000_000).contains(&points),
                    "O custo deve ficar entre 1 e 1.000.000 pontos."
                );
                body["channel_points_voting_enabled"] = json!(true);
                body["channel_points_per_vote"] = json!(points);
            }
            Plan::new(Method::POST, "polls").json(body)
        }
        "endpoll" | "terminatepoll" | "archivepoll" | "deletepoll" => {
            owner(actor, channel)?;
            // Helix supports archiving (hide from the public), not deletion.
            let status = if matches!(op, "endpoll" | "terminatepoll") {
                "TERMINATED"
            } else {
                "ARCHIVED"
            };
            Plan::new(Method::PATCH, "polls").json(json!({
                "broadcaster_id": channel,
                "id": event_id(&i.id)?,
                "status": status,
            }))
        }
        "predictions" => {
            owner(actor, channel)?;
            let plan = list("predictions", channel, "25", &i.extra)?;
            if i.id.trim().is_empty() {
                plan
            } else {
                plan.q("id", event_id(&i.id)?)
            }
        }
        "prediction" => {
            owner(actor, channel)?;
            Plan::new(Method::POST, "predictions").json(json!({
                "broadcaster_id": channel,
                "title": text_value(&i.text, "O título", 1, 45)?,
                "outcomes": choices(&i.extra, 10)?,
                "prediction_window": duration(i.number, 1, 1800)?,
            }))
        }
        "lockprediction" | "cancelprediction" | "resolveprediction" => {
            owner(actor, channel)?;
            let status = match op {
                "lockprediction" => "LOCKED",
                "cancelprediction" => "CANCELED",
                _ => "RESOLVED",
            };
            let mut body = json!({
                "broadcaster_id": channel,
                "id": event_id(&i.id)?,
                "status": status,
            });
            if status == "RESOLVED" {
                body["winning_outcome_id"] = json!(event_id(&i.option)?);
            }
            Plan::new(Method::PATCH, "predictions").json(body)
        }
        "commercial" => {
            owner(actor, channel)?;
            let length = i.number.context("Selecione a duração do comercial.")?;
            ensure!(
                [30, 60, 90, 120, 150, 180].contains(&length),
                "Escolha 30, 60, 90, 120, 150 ou 180 segundos."
            );
            Plan::new(Method::POST, "channels/commercial").json(json!({
                "broadcaster_id": channel,
                "length": length,
            }))
        }
        "marker" => {
            // Helix validates that a non-owner is an editor, not just a moderator.
            let description = text_value(&i.text, "A descrição", 0, 140)?;
            let mut body = json!({ "user_id": channel });
            if !description.is_empty() {
                body["description"] = json!(description);
            }
            Plan::new(Method::POST, "streams/markers").json(body)
        }
        "goals" => {
            owner(actor, channel)?;
            Plan::new(Method::GET, "goals").q("broadcaster_id", channel)
        }
        "mods" | "vips" => {
            owner(actor, channel)?;
            let path = if op == "mods" {
                "moderation/moderators"
            } else {
                "channels/vips"
            };
            list(path, channel, "100", &i.extra)?
        }
        "mod" | "unmod" | "vip" | "unvip" => {
            let target = target_user(target, channel)?;
            let removing = matches!(op, "unmod" | "unvip");
            if !(removing && target == actor) {
                owner(actor, channel)?;
            }
            let path = if matches!(op, "mod" | "unmod") {
                "moderation/moderators"
            } else {
                "channels/vips"
            };
            let method = if removing {
                Method::DELETE
            } else {
                Method::POST
            };
            Plan::new(method, path)
                .q("broadcaster_id", channel)
                .q("user_id", target)
        }
        _ => return Ok(None),
    };
    Ok(Some(plan))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> Input {
        Input {
            target: String::new(),
            text: String::new(),
            number: None,
            option: String::new(),
            id: String::new(),
            extra: String::new(),
        }
    }

    #[test]
    fn mod_shoutout_cannot_be_used_as_raid_and_self_targets_fail() {
        let i = input();
        assert!(plan("shoutout", &i, "123", "456", Some("789"))
            .unwrap()
            .is_some());
        assert!(plan("raid", &i, "123", "456", Some("789")).is_err());
        assert!(plan("raid", &i, "456", "456", Some("456")).is_err());
        assert!(plan("unraid", &i, "456", "456", None).unwrap().is_some());
    }

    #[test]
    fn raid_and_shoutout_use_distinct_identity_parameters() {
        let i = input();
        let raid = plan("raid", &i, "456", "456", Some("789"))
            .unwrap()
            .unwrap();
        assert_eq!(raid.method, Method::POST);
        assert_eq!(raid.path, "raids");
        assert_eq!(
            raid.query,
            vec![
                ("from_broadcaster_id", "456".into()),
                ("to_broadcaster_id", "789".into())
            ]
        );
        assert!(raid.body.is_none());
        let cancel = plan("unraid", &i, "456", "456", None).unwrap().unwrap();
        assert_eq!(cancel.method, Method::DELETE);
        assert_eq!(cancel.query, vec![("broadcaster_id", "456".into())]);
        let shoutout = plan("shoutout", &i, "123", "456", Some("789"))
            .unwrap()
            .unwrap();
        assert_eq!(shoutout.path, "chat/shoutouts");
        assert_eq!(
            shoutout.query.last().unwrap(),
            &("moderator_id", "123".into())
        );
    }

    #[test]
    fn user_token_announcement_omits_app_token_only_option() {
        let mut i = input();
        i.text = "Boas-vindas!".into();
        i.option = "orange".into();
        let p = plan("announce", &i, "123", "456", None).unwrap().unwrap();
        assert_eq!(p.method, Method::POST);
        assert_eq!(p.path, "chat/announcements");
        assert_eq!(
            p.body,
            Some(json!({"message": "Boas-vindas!", "color": "orange"}))
        );
    }

    #[test]
    fn events_validate_choices_and_winning_outcome() {
        let mut i = input();
        i.text = "Qual jogo?".into();
        i.extra = "Forza\nAssetto Corsa".into();
        i.number = Some(14);
        assert!(plan("poll", &i, "456", "456", None).is_err());
        assert!(plan("prediction", &i, "456", "456", None)
            .unwrap()
            .is_some());
        i.number = Some(15);
        assert!(plan("poll", &i, "456", "456", None).unwrap().is_some());
        i.id = "event-42".into();
        assert!(plan("resolveprediction", &i, "456", "456", None).is_err());
        i.option = "option-2".into();
        assert!(plan("resolveprediction", &i, "456", "456", None)
            .unwrap()
            .is_some());
        i.extra = "Game\ngame".into();
        assert!(plan("poll", &i, "456", "456", None).is_err());
    }

    #[test]
    fn a_moderator_cannot_remove_someone_elses_role() {
        let i = input();
        assert!(plan("unmod", &i, "123", "456", Some("789")).is_err());
        assert!(plan("unmod", &i, "123", "456", Some("123"))
            .unwrap()
            .is_some());
        assert!(plan("vip", &i, "123", "456", Some("123")).is_err());
    }
}
