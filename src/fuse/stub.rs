//! Stub implementation when FUSE is not available
//!
//! Provides the same API but returns errors when trying to mount.

use std::path::Path;
use thiserror::Error;

/// Error type for FUSE operations
#[derive(Debug, Error)]
pub enum FuseError {
    #[error("FUSE support not compiled in. Enable the 'fuse' feature.")]
    NotCompiled,

    #[error("macFUSE not installed. Run: brew install macfuse")]
    MacFuseNotInstalled,

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Configuration for the FUSE filesystem
#[derive(Debug, Clone)]
pub struct FuseConfig {
    /// Mount point path
    pub mount_point: std::path::PathBuf,
    /// Allow other users to access the mount
    pub allow_other: bool,
    /// Read-only mount
    pub read_only: bool,
    /// Enable direct I/O (bypass page cache)
    pub direct_io: bool,
    /// Foreground mode (don't daemonize)
    pub foreground: bool,
}

impl Default for FuseConfig {
    fn default() -> Self {
        Self {
            mount_point: std::path::PathBuf::from("/tmp/stargz"),
            allow_other: false,
            read_only: true,
            direct_io: false,
            foreground: true,
        }
    }
}

impl FuseConfig {
    /// Create config with a specific mount point
    pub fn with_mount_point(mount_point: impl Into<std::path::PathBuf>) -> Self {
        Self {
            mount_point: mount_point.into(),
            ..Default::default()
        }
    }
}

/// Stub FUSE filesystem (non-functional without fuse feature)
pub struct StargzFuse {
    config: FuseConfig,
}

impl StargzFuse {
    /// Create a new FUSE filesystem
    pub fn new(config: FuseConfig) -> Self {
        Self { config }
    }

    /// Get the mount point
    pub fn mount_point(&self) -> &Path {
        &self.config.mount_point
    }

    /// Mount the filesystem (stub - always returns error)
    pub fn mount(&self) -> Result<(), FuseError> {
        Err(FuseError::NotCompiled)
    }

    /// Check if FUSE is available on this system
    pub fn is_available() -> bool {
        false
    }

    /// Get instructions for enabling FUSE
    pub fn enable_instructions() -> &'static str {
        r#"
FUSE support is not compiled into this binary.

To enable FUSE support:

1. Install macFUSE (macOS) or libfuse (Linux):
   macOS: brew install macfuse
   Linux: apt install libfuse-dev  (or dnf install fuse-devel)

2. On macOS, approve the kernel extension:
   System Settings → Privacy & Security → Allow "osxfuse"

3. Rebuild with the fuse feature:
   cargo build --features fuse

4. Run as root or with CAP_SYS_ADMIN capability
"#
    }
}

/// Handle for an active FUSE session (stub)
pub struct FuseSession {
    _private: (),
}

impl FuseSession {
    /// Wait for the session to end (stub)
    pub fn wait(self) -> Result<(), FuseError> {
        Err(FuseError::NotCompiled)
    }

    /// Unmount the filesystem (stub)
    pub fn unmount(self) -> Result<(), FuseError> {
        Err(FuseError::NotCompiled)
    }
}
