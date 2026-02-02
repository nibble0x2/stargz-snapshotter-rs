//! Layer lifecycle management
//!
//! Manages the preparation, mounting, and cleanup of eStargz layers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use thiserror::Error;

use crate::cache::TieredCache;
use crate::estargz::Jtoc;

/// Error type for layer operations
#[derive(Debug, Error)]
pub enum LayerError {
    #[error("Layer not found: {0}")]
    NotFound(String),

    #[error("Layer already exists: {0}")]
    AlreadyExists(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid digest: {0}")]
    InvalidDigest(String),

    #[error("Layer is in use")]
    InUse,
}

/// State of a managed layer
#[derive(Debug, Clone)]
pub enum LayerState {
    /// Layer is being prepared (downloading TOC)
    Preparing,
    /// Layer is ready to be mounted
    Ready,
    /// Layer is mounted and in use
    Mounted { mount_point: PathBuf },
    /// Layer is being removed
    Removing,
}

/// Information about a managed layer
#[derive(Debug, Clone)]
pub struct LayerInfo {
    /// Layer digest (e.g., "sha256:abc123...")
    pub digest: String,
    /// Current state
    pub state: LayerState,
    /// Registry URL this layer came from
    pub registry: String,
    /// Repository name
    pub repository: String,
    /// Size in bytes (compressed)
    pub size: u64,
    /// Number of references to this layer
    pub ref_count: u32,
    /// TOC if loaded
    pub toc: Option<Arc<Jtoc>>,
}

/// Manages layer lifecycle
pub struct LayerManager {
    /// Root directory for layer data
    root: PathBuf,
    /// Active layers
    layers: RwLock<HashMap<String, LayerInfo>>,
    /// Cache for chunk data
    cache: Arc<TieredCache>,
}

impl LayerManager {
    /// Create a new layer manager
    pub fn new(root: impl Into<PathBuf>, cache: TieredCache) -> Self {
        Self {
            root: root.into(),
            layers: RwLock::new(HashMap::new()),
            cache: Arc::new(cache),
        }
    }

    /// Get the root directory
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// List all managed layers
    pub fn list(&self) -> Vec<LayerInfo> {
        let layers = self.layers.read().unwrap();
        layers.values().cloned().collect()
    }

    /// Get info about a specific layer
    pub fn get(&self, digest: &str) -> Option<LayerInfo> {
        let layers = self.layers.read().unwrap();
        layers.get(digest).cloned()
    }

    /// Check if a layer exists
    pub fn exists(&self, digest: &str) -> bool {
        let layers = self.layers.read().unwrap();
        layers.contains_key(digest)
    }

    /// Prepare a layer for use
    ///
    /// This downloads the TOC and prepares the layer for mounting.
    pub fn prepare(
        &self,
        digest: &str,
        registry: &str,
        repository: &str,
    ) -> Result<(), LayerError> {
        // Validate digest format
        if !digest.starts_with("sha256:") && !digest.starts_with("sha512:") {
            return Err(LayerError::InvalidDigest(digest.to_string()));
        }

        let mut layers = self.layers.write().unwrap();

        // Check if already exists
        if layers.contains_key(digest) {
            return Err(LayerError::AlreadyExists(digest.to_string()));
        }

        // Create layer info in Preparing state
        let info = LayerInfo {
            digest: digest.to_string(),
            state: LayerState::Preparing,
            registry: registry.to_string(),
            repository: repository.to_string(),
            size: 0,
            ref_count: 0,
            toc: None,
        };

        layers.insert(digest.to_string(), info);

        // TODO: Actually download TOC and prepare layer
        // This would involve:
        // 1. Probe the blob to get size
        // 2. Fetch the footer
        // 3. Fetch and parse the TOC
        // 4. Cache the TOC
        // 5. Update state to Ready

        Ok(())
    }

    /// Mark a layer as ready
    pub fn mark_ready(&self, digest: &str, toc: Jtoc, size: u64) -> Result<(), LayerError> {
        let mut layers = self.layers.write().unwrap();

        let info = layers
            .get_mut(digest)
            .ok_or_else(|| LayerError::NotFound(digest.to_string()))?;

        info.state = LayerState::Ready;
        info.size = size;
        info.toc = Some(Arc::new(toc));

        Ok(())
    }

    /// Mount a layer
    pub fn mount(&self, digest: &str, mount_point: PathBuf) -> Result<(), LayerError> {
        let mut layers = self.layers.write().unwrap();

        let info = layers
            .get_mut(digest)
            .ok_or_else(|| LayerError::NotFound(digest.to_string()))?;

        info.state = LayerState::Mounted {
            mount_point: mount_point.clone(),
        };
        info.ref_count += 1;

        Ok(())
    }

    /// Unmount a layer
    pub fn unmount(&self, digest: &str) -> Result<(), LayerError> {
        let mut layers = self.layers.write().unwrap();

        let info = layers
            .get_mut(digest)
            .ok_or_else(|| LayerError::NotFound(digest.to_string()))?;

        if info.ref_count > 0 {
            info.ref_count -= 1;
        }

        if info.ref_count == 0 {
            info.state = LayerState::Ready;
        }

        Ok(())
    }

    /// Remove a layer
    pub fn remove(&self, digest: &str) -> Result<(), LayerError> {
        let mut layers = self.layers.write().unwrap();

        let info = layers
            .get(digest)
            .ok_or_else(|| LayerError::NotFound(digest.to_string()))?;

        // Can't remove if in use
        if info.ref_count > 0 {
            return Err(LayerError::InUse);
        }

        layers.remove(digest);

        // TODO: Clean up cached data

        Ok(())
    }

    /// Increment reference count
    pub fn add_ref(&self, digest: &str) -> Result<(), LayerError> {
        let mut layers = self.layers.write().unwrap();

        let info = layers
            .get_mut(digest)
            .ok_or_else(|| LayerError::NotFound(digest.to_string()))?;

        info.ref_count += 1;
        Ok(())
    }

    /// Decrement reference count
    pub fn release_ref(&self, digest: &str) -> Result<u32, LayerError> {
        let mut layers = self.layers.write().unwrap();

        let info = layers
            .get_mut(digest)
            .ok_or_else(|| LayerError::NotFound(digest.to_string()))?;

        if info.ref_count > 0 {
            info.ref_count -= 1;
        }

        Ok(info.ref_count)
    }

    /// Get cache reference
    pub fn cache(&self) -> Arc<TieredCache> {
        Arc::clone(&self.cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::MemoryCache;

    fn test_manager() -> LayerManager {
        let cache = TieredCache::memory_only(1024);
        LayerManager::new("/tmp/test-layers", cache)
    }

    #[test]
    fn test_prepare_layer() {
        let mgr = test_manager();
        
        let result = mgr.prepare("sha256:abc123", "docker.io", "library/alpine");
        assert!(result.is_ok());
        
        assert!(mgr.exists("sha256:abc123"));
        
        // Can't prepare again
        let result = mgr.prepare("sha256:abc123", "docker.io", "library/alpine");
        assert!(matches!(result, Err(LayerError::AlreadyExists(_))));
    }

    #[test]
    fn test_invalid_digest() {
        let mgr = test_manager();
        
        let result = mgr.prepare("invalid", "docker.io", "library/alpine");
        assert!(matches!(result, Err(LayerError::InvalidDigest(_))));
    }
}
