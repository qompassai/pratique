//! Process configuration: which single pack to load, where its audit log
//! lives, and per-check mode overrides. Configuration is the only mode
//! flip mechanism; governance around flips is operational, not coded.
//!
//! Precedence: `--pack` flag > `PRATIQUE_PACK` env > config file >
//! `packs/ntranch` next to the working directory. Audit log: config file >
//! `PRATIQUE_AUDIT_LOG` env > the pack's own `audit_log` name (resolved
//! inside the pack directory, so different packs never share a log file) >
//! `~/.local/share/pratique/<pack_id>.jsonl`.
//!
//! The config file itself resolves as: `--config` flag >
//! `PRATIQUE_CONFIG` env > `$XDG_CONFIG_HOME/pratique/pratique.toml`
//! (env-first; fallback `~/.config/pratique/pratique.toml`) when that
//! file exists. A missing XDG file is not an error — the defaults
//! above apply. Files named by flag/env keep the historical JSON
//! shape; the XDG default file is TOML (chosen by the `.toml`
//! extension).

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::Deserialize;

use crate::rules::{LoadedPack, Mode};

/// Environment variable naming the pack directory.
pub const ENV_PACK: &str = "PRATIQUE_PACK";
/// Environment variable naming the config file.
pub const ENV_CONFIG: &str = "PRATIQUE_CONFIG";
/// Environment variable overriding the audit log path.
pub const ENV_AUDIT_LOG: &str = "PRATIQUE_AUDIT_LOG";

/// Loaded configuration.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Pack directory chosen by flag/env/config, if any.
    pub pack_dir: Option<PathBuf>,
    /// Audit log path override, if any.
    pub audit_log: Option<PathBuf>,
    /// Per-check mode overrides by check id.
    pub modes: BTreeMap<String, Mode>,
}

#[derive(Debug, Deserialize)]
struct ConfigFile {
    #[serde(default)]
    pack_dir: Option<String>,
    #[serde(default)]
    audit_log: Option<String>,
    #[serde(default)]
    modes: BTreeMap<String, String>,
}

/// Why configuration could not be loaded.
#[derive(Debug)]
pub enum ConfigError {
    /// The config file could not be read or parsed.
    File { path: PathBuf, message: String },
    /// A mode value was neither `audit` nor `enforce`.
    BadMode { check_id: String, value: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::File { path, message } => {
                write!(f, "config file {}: {message}", path.display())
            }
            ConfigError::BadMode { check_id, value } => {
                write!(f, "check {check_id} has unknown mode {value:?}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Load configuration from an optional explicit file path, falling
    /// back to `PRATIQUE_CONFIG`. A missing env pointer is fine; a named
    /// but unreadable file is an error.
    ///
    /// # Errors
    /// Returns [`ConfigError`] for unreadable/malformed files and bad
    /// mode spellings.
    pub fn load(explicit_path: Option<PathBuf>) -> Result<Self, ConfigError> {
        let path = explicit_path
            .or_else(|| std::env::var_os(ENV_CONFIG).map(PathBuf::from))
            .or_else(|| {
                let candidate = xdg_config_path()?;
                candidate.exists().then_some(candidate)
            });
        let mut config = Config::default();
        if let Some(path) = path {
            let bytes = std::fs::read(&path).map_err(|err| ConfigError::File {
                path: path.clone(),
                message: err.to_string(),
            })?;
            let file: ConfigFile = if path.extension().is_some_and(|ext| ext == "toml") {
                let text = String::from_utf8(bytes).map_err(|err| ConfigError::File {
                    path: path.clone(),
                    message: err.to_string(),
                })?;
                toml::from_str(&text).map_err(|err| ConfigError::File {
                    path: path.clone(),
                    message: err.to_string(),
                })?
            } else {
                serde_json::from_slice(&bytes).map_err(|err| ConfigError::File {
                    path: path.clone(),
                    message: err.to_string(),
                })?
            };
            config.pack_dir = file.pack_dir.map(PathBuf::from);
            config.audit_log = file.audit_log.map(PathBuf::from);
            for (check_id, value) in file.modes {
                let mode = Mode::parse(&value).ok_or(ConfigError::BadMode {
                    check_id: check_id.clone(),
                    value,
                })?;
                config.modes.insert(check_id, mode);
            }
        }
        if let Some(env_pack) = std::env::var_os(ENV_PACK) {
            config.pack_dir = Some(PathBuf::from(env_pack));
        }
        if let Some(env_log) = std::env::var_os(ENV_AUDIT_LOG) {
            config.audit_log = Some(PathBuf::from(env_log));
        }
        Ok(config)
    }

    /// The pack directory this process will load: flag beats env beats
    /// config file beats the default `packs/ntranch`.
    #[must_use]
    pub fn resolve_pack_dir(&self, flag: Option<PathBuf>) -> PathBuf {
        flag.or_else(|| self.pack_dir.clone())
            .unwrap_or_else(|| PathBuf::from("packs").join("ntranch"))
    }

    /// The audit log path for a loaded pack, per the precedence above.
    #[must_use]
    pub fn resolve_audit_log(&self, pack: &LoadedPack) -> PathBuf {
        if let Some(path) = &self.audit_log {
            return path.clone();
        }
        if let Some(name) = &pack.audit_log_name {
            return pack.pack_dir.join(name);
        }
        let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
        home.join(".local")
            .join("share")
            .join("pratique")
            .join(format!("{}.jsonl", pack.pack_id))
    }
}

/// The config home: `$XDG_CONFIG_HOME` when set non-empty, else
/// `$HOME/.config`. Pure for testability.
fn config_home(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    home.map(|h| PathBuf::from(h).join(".config"))
}

/// The default config file: `<config home>/pratique/pratique.toml`.
fn xdg_config_path() -> Option<PathBuf> {
    config_home(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
    .map(|home| home.join("pratique").join("pratique.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn config_home_prefers_xdg() {
        let got = config_home(
            Some(OsString::from("/cfg")),
            Some(OsString::from("/home/u")),
        );
        assert_eq!(got, Some(PathBuf::from("/cfg")));
    }

    #[test]
    fn config_home_falls_back_to_dot_config() {
        let got = config_home(None, Some(OsString::from("/home/u")));
        assert_eq!(got, Some(PathBuf::from("/home/u/.config")));
        let got = config_home(Some(OsString::new()), Some(OsString::from("/home/u")));
        assert_eq!(got, Some(PathBuf::from("/home/u/.config")));
    }

    #[test]
    fn toml_config_file_parses() {
        let dir = std::env::temp_dir().join(format!("pratique-cfg-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pratique.toml");
        std::fs::write(
            &path,
            "pack_dir = \"/packs/q\"
[modes]
name_rule = \"enforce\"
",
        )
        .unwrap();
        let config = Config::load(Some(path)).unwrap();
        assert_eq!(config.pack_dir, Some(PathBuf::from("/packs/q")));
        assert_eq!(config.modes.get("name_rule"), Some(&Mode::Enforce));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn json_config_file_still_parses() {
        let dir = std::env::temp_dir().join(format!("pratique-cfg-json-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, "{\"pack_dir\": \"/packs/j\"}").unwrap();
        let config = Config::load(Some(path)).unwrap();
        assert_eq!(config.pack_dir, Some(PathBuf::from("/packs/j")));
        std::fs::remove_dir_all(&dir).ok();
    }
}
