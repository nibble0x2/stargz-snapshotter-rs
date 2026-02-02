//! Disk-based cache store
//!
//! Stores fetched chunks on disk with content-addressable storage.

use sha2::{Sha256, Digest};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Errors from cache operations
#[derive(Debug, Error)]
pub enum CacheError {
    #[error("IO error: {0}")]
    Io(#[from] io::Error),
    
    #[error("Cache miss for key: {0}")]
    Miss(String),
    
    #[error("Invalid cache entry")]
    Invalid,
    
    #[error("Cache full")]
    Full,
}

/// Configuration for the disk cache
#[derive(Debug, Clone)]
pub struct CacheConfig {
    /// Root directory for cache storage
    pub root: PathBuf,
    /// Maximum cache size in bytes (0 = unlimited)
    pub max_size: u64,
    /// Whether to verify content on read
    pub verify_on_read: bool,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            root: PathBuf::from("/var/cache/stargz-snapshotter"),
            max_size: 10 * 1024 * 1024 * 1024, // 10 GB default
            verify_on_read: false,
        }
    }
}

impl CacheConfig {
    /// Create a config with a custom root directory
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            ..Default::default()
        }
    }
}

/// Disk-based cache for chunk data
pub struct DiskCache {
    config: CacheConfig,
}

impl DiskCache {
    /// Create a new disk cache
    pub fn new(config: CacheConfig) -> Result<Self, CacheError> {
        // Ensure cache directories exist
        fs::create_dir_all(&config.root)?;
        fs::create_dir_all(config.root.join("blobs"))?;
        fs::create_dir_all(config.root.join("chunks"))?;
        
        Ok(Self { config })
    }

    /// Get the cache root directory
    pub fn root(&self) -> &Path {
        &self.config.root
    }

    /// Generate a cache key from a digest
    fn cache_path(&self, digest: &str, kind: &str) -> PathBuf {
        // Use first 2 chars as subdirectory for better filesystem performance
        let clean_digest = digest.replace("sha256:", "").replace(":", "_");
        let subdir = if clean_digest.len() >= 2 {
            &clean_digest[..2]
        } else {
            "00"
        };
        
        self.config.root
            .join(kind)
            .join(subdir)
            .join(&clean_digest)
    }

    /// Check if a chunk is cached
    pub fn has(&self, digest: &str) -> bool {
        self.cache_path(digest, "chunks").exists()
    }

    /// Get a cached chunk
    pub fn get(&self, digest: &str) -> Result<Vec<u8>, CacheError> {
        let path = self.cache_path(digest, "chunks");
        
        if !path.exists() {
            return Err(CacheError::Miss(digest.to_string()));
        }

        let mut file = File::open(&path)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;

        // Optionally verify content
        if self.config.verify_on_read {
            let hash = format!("sha256:{:x}", Sha256::digest(&data));
            if !digest.contains(&hash[7..]) && !hash.contains(digest) {
                return Err(CacheError::Invalid);
            }
        }

        Ok(data)
    }

    /// Store a chunk in the cache
    pub fn put(&self, digest: &str, data: &[u8]) -> Result<(), CacheError> {
        let path = self.cache_path(digest, "chunks");
        
        // Create parent directory
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Write atomically using temp file
        let temp_path = path.with_extension("tmp");
        let mut file = File::create(&temp_path)?;
        file.write_all(data)?;
        file.sync_all()?;
        
        fs::rename(&temp_path, &path)?;
        
        Ok(())
    }

    /// Remove a cached chunk
    pub fn remove(&self, digest: &str) -> Result<(), CacheError> {
        let path = self.cache_path(digest, "chunks");
        if path.exists() {
            fs::remove_file(&path)?;
        }
        Ok(())
    }

    /// Clear all cached data
    pub fn clear(&self) -> Result<(), CacheError> {
        if self.config.root.exists() {
            fs::remove_dir_all(&self.config.root)?;
            fs::create_dir_all(&self.config.root)?;
            fs::create_dir_all(self.config.root.join("blobs"))?;
            fs::create_dir_all(self.config.root.join("chunks"))?;
        }
        Ok(())
    }

    /// Get current cache size in bytes
    pub fn size(&self) -> Result<u64, CacheError> {
        let mut total = 0u64;
        
        for kind in &["blobs", "chunks"] {
            let dir = self.config.root.join(kind);
            if dir.exists() {
                total += dir_size(&dir)?;
            }
        }
        
        Ok(total)
    }

    /// Store a blob (layer) TOC
    pub fn put_toc(&self, digest: &str, toc_json: &[u8]) -> Result<(), CacheError> {
        let path = self.cache_path(digest, "blobs").with_extension("toc.json");
        
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let temp_path = path.with_extension("tmp");
        let mut file = File::create(&temp_path)?;
        file.write_all(toc_json)?;
        file.sync_all()?;
        
        fs::rename(&temp_path, &path)?;
        
        Ok(())
    }

    /// Get a cached TOC
    pub fn get_toc(&self, digest: &str) -> Result<Vec<u8>, CacheError> {
        let path = self.cache_path(digest, "blobs").with_extension("toc.json");
        
        if !path.exists() {
            return Err(CacheError::Miss(digest.to_string()));
        }

        let mut file = File::open(&path)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        
        Ok(data)
    }

    /// Check if a TOC is cached
    pub fn has_toc(&self, digest: &str) -> bool {
        self.cache_path(digest, "blobs").with_extension("toc.json").exists()
    }
}

/// Calculate directory size recursively
fn dir_size(path: &Path) -> Result<u64, CacheError> {
    let mut total = 0u64;
    
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let path = entry.path();
            
            if path.is_dir() {
                total += dir_size(&path)?;
            } else {
                total += entry.metadata()?.len();
            }
        }
    }
    
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cache_put_get() {
        let temp = TempDir::new().unwrap();
        let config = CacheConfig::with_root(temp.path());
        let cache = DiskCache::new(config).unwrap();

        let digest = "sha256:abc123def456";
        let data = b"hello world";

        // Initially not cached
        assert!(!cache.has(digest));
        assert!(cache.get(digest).is_err());

        // Store
        cache.put(digest, data).unwrap();

        // Now cached
        assert!(cache.has(digest));
        let retrieved = cache.get(digest).unwrap();
        assert_eq!(retrieved, data);

        // Remove
        cache.remove(digest).unwrap();
        assert!(!cache.has(digest));
    }

    #[test]
    fn test_cache_toc() {
        let temp = TempDir::new().unwrap();
        let config = CacheConfig::with_root(temp.path());
        let cache = DiskCache::new(config).unwrap();

        let digest = "sha256:layer123";
        let toc = br#"{"version":1,"entries":[]}"#;

        assert!(!cache.has_toc(digest));
        
        cache.put_toc(digest, toc).unwrap();
        
        assert!(cache.has_toc(digest));
        let retrieved = cache.get_toc(digest).unwrap();
        assert_eq!(retrieved, toc);
    }
}
