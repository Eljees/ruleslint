use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_MAX_FILE_TOKENS: usize = 4_000;
pub const DEFAULT_MAX_TOTAL_TOKENS: usize = 12_000;
pub const DEFAULT_CONTEXT_WINDOW: usize = 200_000;
pub const CONFIG_FILE_NAME: &str = ".ruleslint.toml";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config file not found: {0}")]
    NotFound(PathBuf),
    #[error("failed to read config file {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to parse config file {path}: {source}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub max_file_tokens: usize,
    pub max_total_tokens: usize,
    pub context_window: usize,
    pub strict: bool,
    pub ignore: Vec<String>,
    pub exclude: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_file_tokens: DEFAULT_MAX_FILE_TOKENS,
            max_total_tokens: DEFAULT_MAX_TOTAL_TOKENS,
            context_window: DEFAULT_CONTEXT_WINDOW,
            strict: false,
            ignore: Vec::new(),
            exclude: Vec::new(),
        }
    }
}

impl Config {
    pub fn load(root: &Path, explicit_path: Option<&Path>) -> Result<Self, ConfigError> {
        let config_path = match explicit_path {
            Some(p) => {
                if !p.exists() {
                    return Err(ConfigError::NotFound(p.to_path_buf()));
                }
                p.to_path_buf()
            }
            None => {
                let candidate = root.join(CONFIG_FILE_NAME);
                if !candidate.exists() {
                    return Ok(Self::default());
                }
                candidate
            }
        };

        let raw = fs::read_to_string(&config_path).map_err(|source| ConfigError::Read {
            path: config_path.clone(),
            source,
        })?;

        let mut cfg: Config = toml::from_str(&raw).map_err(|source| ConfigError::Parse {
            path: config_path,
            source,
        })?;

        cfg.ignore = cfg.ignore.into_iter().map(|r| r.to_uppercase()).collect();
        Ok(cfg)
    }

    pub fn is_rule_ignored(&self, rule_id: &str) -> bool {
        let upper = rule_id.to_uppercase();
        self.ignore.iter().any(|r| r == &upper)
    }

    pub fn default_toml() -> &'static str {
        r#"# ruleslint configuration
# See https://github.com/namnhcntt/ruleslint for rule documentation.

max_file_tokens = 4000
max_total_tokens = 12000
context_window = 200000
strict = false

# Rule IDs to ignore (e.g. ["RL003", "RL006"])
ignore = []

# Glob patterns of paths to exclude from discovery
exclude = []
"#
    }
}
