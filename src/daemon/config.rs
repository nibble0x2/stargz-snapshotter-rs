//! Daemon configuration

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Complete daemon configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonConfig {
    /// Daemon settings
    #[serde(default)]
    pub daemon: DaemonSettings,
    
    /// FUSE settings
    #[serde(default)]
    pub fuse: FuseSettings,
    
    /// Cache settings
    #[serde(default)]
    pub cache: CacheSettings,
    
    /// Registry configurations
    #[serde(default)]
    pub registry: HashMap<String, RegistryConfig>,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            daemon: DaemonSettings::default(),
            fuse: FuseSettings::default(),
            cache: CacheSettings::default(),
            registry: HashMap::new(),
        }
    }
}

/// Daemon-specific settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonSettings {
    /// Unix socket path for API
    #[serde(default = "default_socket")]
    pub socket: PathBuf,
    
    /// Root directory for daemon data
    #[serde(default = "default_root")]
    pub root: PathBuf,
    
    /// Log level (trace, debug, info, warn, error)
    #[serde(default = "default_log_level")]
    pub log_level: String,
    
    /// HTTP API address (optional)
    pub http_address: Option<String>,
}

fn default_socket() -> PathBuf {
    PathBuf::from("/run/stargz-snapshotter/snapshotter.sock")
}

fn default_root() -> PathBuf {
    PathBuf::from("/var/lib/stargz")
}

fn default_log_level() -> String {
    "info".to_string()
}

impl Default for DaemonSettings {
    fn default() -> Self {
        Self {
            socket: default_socket(),
            root: default_root(),
            log_level: default_log_level(),
            http_address: None,
        }
    }
}

/// FUSE-specific settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FuseSettings {
    /// Mount point for layers
    #[serde(default = "default_mount_point")]
    pub mount_point: PathBuf,
    
    /// Allow other users to access
    #[serde(default)]
    pub allow_other: bool,
    
    /// Foreground mode (don't daemonize FUSE)
    #[serde(default = "default_true")]
    pub foreground: bool,
}

fn default_mount_point() -> PathBuf {
    PathBuf::from("/var/lib/stargz/layers")
}

fn default_true() -> bool {
    true
}

impl Default for FuseSettings {
    fn default() -> Self {
        Self {
            mount_point: default_mount_point(),
            allow_other: false,
            foreground: true,
        }
    }
}

/// Cache-specific settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheSettings {
    /// Cache root directory
    #[serde(default = "default_cache_root")]
    pub root: PathBuf,
    
    /// Maximum disk cache size (e.g., "10G", "500M")
    #[serde(default = "default_max_size")]
    pub max_size: String,
    
    /// Memory cache size (e.g., "256M", "1G")
    #[serde(default = "default_memory_size")]
    pub memory_size: String,
    
    /// Verify content on read
    #[serde(default)]
    pub verify_on_read: bool,
}

fn default_cache_root() -> PathBuf {
    PathBuf::from("/var/lib/stargz/cache")
}

fn default_max_size() -> String {
    "10G".to_string()
}

fn default_memory_size() -> String {
    "256M".to_string()
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            root: default_cache_root(),
            max_size: default_max_size(),
            memory_size: default_memory_size(),
            verify_on_read: false,
        }
    }
}

/// Registry-specific configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryConfig {
    /// Mirror URLs
    #[serde(default)]
    pub mirrors: Vec<String>,
    
    /// Skip TLS verification
    #[serde(default)]
    pub insecure: bool,
    
    /// Custom CA certificate path
    pub ca_cert: Option<PathBuf>,
    
    /// Authentication (base64 encoded user:pass)
    pub auth: Option<String>,
}

impl DaemonConfig {
    /// Load configuration from a TOML file
    pub fn from_file(path: &std::path::Path) -> Result<Self, ConfigError> {
        let content = std::fs::read_to_string(path)?;
        let config: DaemonConfig = toml::from_str(&content)?;
        Ok(config)
    }

    /// Save configuration to a TOML file
    pub fn to_file(&self, path: &std::path::Path) -> Result<(), ConfigError> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Parse a size string (e.g., "10G", "500M") to bytes
    pub fn parse_size(s: &str) -> Option<u64> {
        let s = s.trim().to_uppercase();
        let (num, multiplier) = if s.ends_with("G") || s.ends_with("GB") {
            (s.trim_end_matches("GB").trim_end_matches("G"), 1024 * 1024 * 1024)
        } else if s.ends_with("M") || s.ends_with("MB") {
            (s.trim_end_matches("MB").trim_end_matches("M"), 1024 * 1024)
        } else if s.ends_with("K") || s.ends_with("KB") {
            (s.trim_end_matches("KB").trim_end_matches("K"), 1024)
        } else {
            (s.as_str(), 1)
        };

        num.trim().parse::<u64>().ok().map(|n| n * multiplier)
    }
}

/// Configuration errors
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("TOML parse error: {0}")]
    TomlParse(#[from] toml::de::Error),
    
    #[error("TOML serialize error: {0}")]
    TomlSerialize(#[from] toml::ser::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_size() {
        assert_eq!(DaemonConfig::parse_size("10G"), Some(10 * 1024 * 1024 * 1024));
        assert_eq!(DaemonConfig::parse_size("500M"), Some(500 * 1024 * 1024));
        assert_eq!(DaemonConfig::parse_size("1024K"), Some(1024 * 1024));
        assert_eq!(DaemonConfig::parse_size("1234"), Some(1234));
    }

    #[test]
    fn test_default_config() {
        let config = DaemonConfig::default();
        assert_eq!(config.daemon.log_level, "info");
        assert_eq!(config.cache.max_size, "10G");
    }
}
