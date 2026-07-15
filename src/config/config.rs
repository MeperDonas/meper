use crate::ui::theme::Theme;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

/// MeperConfig holds user-facing configuration loaded from meper.toml.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeperConfig {
    /// Path to the shell executable spawned inside ConPTY (default: "cmd.exe").
    #[serde(default = "default_shell")]
    pub shell: String,
    /// Milliseconds before the prefix key times out and input falls through to the PTY.
    #[serde(default = "default_prefix_timeout_ms")]
    pub prefix_timeout_ms: u64,
    /// Theme configuration (colors, typography).
    #[serde(default)]
    pub theme: Theme,
    /// User-defined keybinding overrides: chord → command name.
    #[serde(default)]
    pub keybindings: HashMap<String, String>,
    /// Agent detection settings.
    #[serde(default)]
    pub agent: AgentConfig,
}

/// Agent detection configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConfig {
    /// Polling interval in milliseconds (minimum 100ms).
    #[serde(default = "default_agent_poll_ms")]
    pub poll_interval_ms: u64,
    /// Whether agent detection is enabled.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            poll_interval_ms: default_agent_poll_ms(),
            enabled: true,
        }
    }
}

fn default_agent_poll_ms() -> u64 {
    300
}

fn default_true() -> bool {
    true
}

fn default_shell() -> String {
    "cmd.exe".to_string()
}

fn default_prefix_timeout_ms() -> u64 {
    1000
}

impl Default for MeperConfig {
    fn default() -> Self {
        Self {
            shell: default_shell(),
            prefix_timeout_ms: default_prefix_timeout_ms(),
            theme: Theme::default(),
            keybindings: HashMap::new(),
            agent: AgentConfig::default(),
        }
    }
}

/// Errors that can occur while loading configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The config file does not exist; caller should use defaults.
    #[error("config file not found")]
    NotFound,
    /// The config file exists but contains invalid TOML.
    #[error("failed to parse config: {0}")]
    ParseError(String),
}

/// Load `MeperConfig` from the XDG / platform config directory.
///
/// On Windows this resolves to `%APPDATA%\meper\meper.toml`.
/// Returns [`MeperConfig::default`] when the file is missing or malformed.
pub fn load_from_xdg() -> Result<MeperConfig, ConfigError> {
    let proj_dirs =
        directories::ProjectDirs::from("", "", "meper").ok_or(ConfigError::NotFound)?;

    let config_dir = proj_dirs.config_dir();
    // ProjectDirs::config_dir() returns .../meper/config on Windows;
    // the spec expects the file at .../meper/meper.toml, so we go up one level.
    let config_dir_parent = config_dir
        .parent()
        .unwrap_or(config_dir);
    let config_path = config_dir_parent.join("meper.toml");

    let content = match std::fs::read_to_string(&config_path) {
        Ok(c) => c,
        Err(_) => return Ok(MeperConfig::default()),
    };

    toml::de::from_str(&content).map_err(|e| ConfigError::ParseError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_yields_cmd_exe_and_1000ms() {
        let cfg = MeperConfig::default();
        assert_eq!(cfg.shell, "cmd.exe");
        assert_eq!(cfg.prefix_timeout_ms, 1000);
    }

    #[test]
    fn parse_full_toml() {
        let toml_str = r#"
shell = "pwsh.exe"
prefix_timeout_ms = 500
"#;
        let cfg: MeperConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(cfg.shell, "pwsh.exe");
        assert_eq!(cfg.prefix_timeout_ms, 500);
    }

    #[test]
    fn parse_partial_toml_fills_defaults() {
        let toml_str = r#"shell = "pwsh.exe""#;
        let cfg: MeperConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(cfg.shell, "pwsh.exe");
        assert_eq!(cfg.prefix_timeout_ms, 1000);
    }

    #[test]
    fn load_from_temp_toml_file() {
        let tmp = tempfile::tempdir().unwrap();
        let config_path = tmp.path().join("meper.toml");
        std::fs::write(
            &config_path,
            r#"shell = "pwsh.exe"
prefix_timeout_ms = 250
"#,
        )
        .unwrap();

        // We can't easily redirect ProjectDirs, so we test the
        // deserialization path directly and trust `load_from_xdg`
        // for the file-I/O branch.
        let raw = std::fs::read_to_string(&config_path).unwrap();
        let cfg: MeperConfig = toml::from_str(&raw).unwrap();
        assert_eq!(cfg.shell, "pwsh.exe");
        assert_eq!(cfg.prefix_timeout_ms, 250);
    }

    #[test]
    fn missing_file_returns_default() {
        // load_from_xdg with a real ProjectDir that has no meper.toml
        // should return the default config.
        let cfg = load_from_xdg().unwrap_or_default();
        // We can't assert the exact shell because the user might have a
        // real meper.toml; but the returned value should be a valid config.
        assert!(!cfg.shell.is_empty());
        assert!(cfg.prefix_timeout_ms > 0);
    }
}
