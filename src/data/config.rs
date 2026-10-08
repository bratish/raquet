use super::storage;
use crate::ui::theme::Theme;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct AppConfig {
    #[serde(skip)]
    source_path: Option<PathBuf>,
    #[serde(default)]
    pub app: AppSettings,
    #[serde(default)]
    pub default_headers: HashMap<String, String>,
    #[serde(default)]
    pub theme: ThemeConfig,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppSettings {
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,

    #[serde(default = "default_max_response_size")]
    pub max_response_size: usize,

    #[serde(default = "default_history_size")]
    pub history_size: usize,

    #[serde(default)]
    pub default_url: String,

    #[serde(default = "default_headers")]
    pub default_headers: HashMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ThemeConfig {
    #[serde(default = "default_theme_name")]
    pub active_theme: String,

    #[serde(default)]
    pub use_nerd_fonts: bool,

    #[serde(default)]
    pub custom_themes: HashMap<String, Theme>,
}

fn default_timeout() -> u64 {
    30
}

fn default_max_response_size() -> usize {
    10 * 1024 * 1024 // 10MB
}

fn default_history_size() -> usize {
    100
}

fn default_theme_name() -> String {
    "Dark Modern".to_string()
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            active_theme: default_theme_name(),
            use_nerd_fonts: false,
            custom_themes: HashMap::new(),
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut default_headers = HashMap::new();
        default_headers.insert("Content-Type".to_string(), "application/json".to_string());
        default_headers.insert("Accept".to_string(), "*/*".to_string());

        default_headers.insert(
            "User-Agent".to_string(),
            format!("raquet/{}", env!("CARGO_PKG_VERSION")),
        );
        default_headers.insert("Connection".to_string(), "keep-alive".to_string());
        default_headers.insert("Content-Length".to_string(), "<calculated>".to_string());
        default_headers.insert("Host".to_string(), "<from url>".to_string());

        Self {
            timeout_seconds: default_timeout(),
            max_response_size: default_max_response_size(),
            history_size: default_history_size(),
            default_url: String::new(),
            default_headers,
        }
    }
}

fn default_headers() -> HashMap<String, String> {
    AppSettings::default().default_headers
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        Self::load_from(&storage::data_dir()?.join("config.toml"))
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            let config = Self {
                source_path: Some(path.to_path_buf()),
                ..Self::default()
            };
            storage::write(path, toml::to_string_pretty(&config)?.as_bytes())?;
            return Ok(config);
        }
        let content =
            std::fs::read_to_string(path).with_context(|| format!("Read {}", path.display()))?;
        let mut table = toml::from_str::<toml::Table>(&content)
            .with_context(|| format!("Parse {}", path.display()))?;
        // 0.1 wrote these settings at the root. Its default_headers table was the
        // entire set, not an overlay on modern defaults. Never rewrite on read.
        let flat = [
            "timeout_seconds",
            "max_response_size",
            "history_size",
            "default_url",
        ];
        if flat.iter().any(|key| table.contains_key(*key)) {
            anyhow::ensure!(
                !table.contains_key("app"),
                "Mixed 0.1 and [app] settings in {}; resolve them on a backup copy",
                path.display()
            );
            let mut settings = toml::Table::new();
            for key in flat {
                if let Some(value) = table.remove(key) {
                    settings.insert(key.into(), value);
                }
            }
            let headers = table
                .remove("default_headers")
                .unwrap_or_else(|| toml::Value::Table(toml::Table::new()));
            settings.insert("default_headers".into(), headers);
            table.insert("app".into(), toml::Value::Table(settings));
        }
        let mut config: Self = toml::Value::Table(table)
            .try_into()
            .with_context(|| format!("Parse {}", path.display()))?;
        config.source_path = Some(path.to_path_buf());
        for (key, value) in &config.default_headers {
            config
                .app
                .default_headers
                .retain(|existing, _| !existing.eq_ignore_ascii_case(key));
            config
                .app
                .default_headers
                .insert(key.clone(), value.clone());
        }
        anyhow::ensure!(
            config.app.timeout_seconds > 0,
            "timeout_seconds must be greater than zero"
        );
        anyhow::ensure!(
            config.app.max_response_size > 0,
            "max_response_size must be greater than zero"
        );
        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        let path = self
            .source_path
            .clone()
            .context("Cannot save an in-memory configuration without a path")?;
        storage::write(&path, toml::to_string_pretty(self)?.as_bytes())
    }
}
