use crate::MainWindow;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use slint::ComponentHandle;
use std::{
    fs,
    path::{Path, PathBuf},
};
pub fn root() -> PathBuf {
    if let Some(p) = std::env::var_os("GUARDIAN_MOD_HOME")
        .filter(|p| !p.is_empty())
        .or_else(|| std::env::var_os("DOT_MOD_HOME").filter(|p| !p.is_empty()))
    {
        return p.into();
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().unwrap_or_else(|| Path::new("."));
    // Cargo builds live under target/release or target/debug. Portable builds live at the root.
    if let Some(target) = dir
        .ancestors()
        .take(7)
        .find(|p| p.file_name().is_some_and(|n| n == "target"))
    {
        if let Some(project) = target.parent().filter(|p| p.join("Cargo.toml").is_file()) {
            return project.into();
        }
    }
    dir.into()
}

#[derive(Serialize, Deserialize)]
struct Settings {
    blocked_domains: String,
    repeat_rule: bool,
}
fn settings_path() -> PathBuf {
    root().join(if cfg!(windows) {
        "guardian-mod-web-settings.json"
    } else {
        "guardian-mod-settings.json"
    })
}

fn save(w: &MainWindow) -> Result<()> {
    let settings = Settings {
        blocked_domains: w.get_blocked_domains().to_string(),
        repeat_rule: w.get_repeat_rule(),
    };
    crate::assistant::blocked_domains(&settings.blocked_domains).map_err(anyhow::Error::msg)?;
    let path = settings_path();
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&settings)?)
        .context("Não foi possível gravar as preferências")?;
    fs::rename(tmp, path).context("Não foi possível atualizar as preferências")
}

fn load_preferences(dir: &Path) -> std::io::Result<Vec<u8>> {
    match fs::read(dir.join("guardian-mod-settings.json")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::read(dir.join("dot-mod-settings.json"))
        }
        result => result,
    }
}

pub fn bind(w: &MainWindow) {
    let loaded = if cfg!(windows) {
        fs::read(settings_path())
    } else {
        load_preferences(&root())
    };
    match loaded {
        Ok(bytes) => match serde_json::from_slice::<Settings>(&bytes) {
            Ok(s) if crate::assistant::blocked_domains(&s.blocked_domains).is_ok() => {
                w.set_blocked_domains(s.blocked_domains.into());
                w.set_repeat_rule(s.repeat_rule);
            }
            _ => w.set_status("Preferências inválidas; usando padrões.".into()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => w.set_status("Não foi possível ler as preferências; usando padrões.".into()),
    }
    let weak = w.as_weak();
    w.on_save_settings(move || {
        if let Some(w) = weak.upgrade() {
            if w.get_chat_active() || w.get_busy() {
                return;
            }
            w.set_status(
                match save(&w) {
                    Ok(()) => "Preferências de triagem salvas.".to_string(),
                    Err(e) => e.to_string(),
                }
                .into(),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_legacy_preferences_only_if_new_file_is_missing() -> Result<()> {
        use std::time::{SystemTime, UNIX_EPOCH};
        let path = std::env::temp_dir().join(format!(
            "guardian-mod-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&path)?;
        let result = (|| -> Result<()> {
            assert_eq!(
                load_preferences(&path).unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            );
            fs::write(
                path.join("dot-mod-settings.json"),
                br#"{"blocked_domains":"example.test","repeat_rule":true}"#,
            )?;
            assert!(serde_json::from_slice::<Settings>(&load_preferences(&path)?)?.repeat_rule);
            fs::write(
                path.join("guardian-mod-settings.json"),
                br#"{"blocked_domains":"","repeat_rule":false}"#,
            )?;
            assert!(!serde_json::from_slice::<Settings>(&load_preferences(&path)?)?.repeat_rule);
            Ok(())
        })();
        fs::remove_dir_all(&path)?;
        result
    }
}
