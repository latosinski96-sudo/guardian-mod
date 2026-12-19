//! Regras de revisão, sem aplicação automática de ações.
use reqwest::Url;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub fn message(raw: &str) -> String {
    raw.chars()
        .filter_map(|c| {
            if c.is_whitespace() {
                Some(' ')
            } else if c.is_control() {
                None
            } else {
                Some(c)
            }
        })
        .take(500)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn domain(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if raw.len() <= 253
        && raw.contains('.')
        && raw.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        Some(raw)
    } else {
        None
    }
}

pub fn blocked_domains(text: &str) -> Result<Vec<String>, &'static str> {
    if text.len() > 4096 {
        return Err("Lista de domínios longa demais.");
    }
    let result = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .map(|s| domain(s).ok_or("Use domínios como exemplo.com, sem URL nem caminho."))
        .collect::<Result<Vec<_>, _>>()?;
    if result.len() > 32 {
        return Err("Use até 32 domínios bloqueados.");
    }
    Ok(result)
}

pub fn blocked_link(text: &str, blocked: &[String]) -> bool {
    if blocked.is_empty() {
        return false;
    }
    text.split_whitespace().any(|token| {
        let token = token.trim_matches(|c: char| {
            matches!(
                c,
                '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';' | '.' | '!'
            )
        });
        let lower = token.to_ascii_lowercase();
        let candidate = if lower.starts_with("www.") {
            format!("https://{token}")
        } else if lower.starts_with("http://") || lower.starts_with("https://") {
            token.to_owned()
        } else {
            return false;
        };
        let Ok(url) = Url::parse(&candidate) else {
            return false;
        };
        let Some(host) = url.host_str().and_then(domain) else {
            return false;
        };
        blocked.iter().any(|d| {
            host.as_str() == d.as_str()
                || host
                    .strip_suffix(d.as_str())
                    .is_some_and(|prefix| prefix.ends_with('.'))
        })
    })
}

#[derive(Default)]
pub struct Repetition(VecDeque<(Instant, String, String)>);

impl Repetition {
    pub fn observe(&mut self, now: Instant, who: &str, text: &str) -> bool {
        let normalized = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        self.0
            .retain(|(t, _, _)| now.saturating_duration_since(*t) < Duration::from_secs(20));
        let prior = self
            .0
            .iter()
            .filter(|(_, u, m)| u == who && m == &normalized)
            .count();
        if self.0.len() >= 600 {
            self.0.pop_front();
        }
        self.0.push_back((now, who.to_owned(), normalized));
        prior == 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn domains_are_not_substring_matches() {
        let d = blocked_domains("exemplo.com; EXEMPLO.org.").unwrap();
        assert!(blocked_link("(https://sub.exemplo.com/oi)", &d));
        assert!(blocked_link("➜ www.exemplo.org.", &d));
        assert!(!blocked_link("https://falsoexemplo.com https://exemplo.com.seguro.org https://exemplo.com@seguro.org", &d));
        assert!(blocked_domains("https://exemplo.com").is_err());
    }
    #[test]
    fn repetition_is_per_sender_and_expires() {
        let t = Instant::now();
        let mut r = Repetition::default();
        assert!(!r.observe(t, "a", " spam  aqui"));
        assert!(!r.observe(t, "a", "SPAM aqui"));
        assert!(!r.observe(t, "b", "spam aqui"));
        assert!(r.observe(t, "a", "spam aqui"));
        assert!(!r.observe(t, "a", "spam aqui"));
        assert!(!r.observe(t + Duration::from_secs(20), "a", "spam aqui"));
    }
}
