//! In-memory LRU cache
//!
//! Fast in-memory cache for frequently accessed chunks.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A simple LRU cache entry
struct CacheEntry {
    data: Vec<u8>,
    /// Access count for simple LFU eviction
    access_count: u64,
}

/// Thread-safe in-memory cache with LRU eviction
pub struct MemoryCache {
    inner: Arc<Mutex<MemoryCacheInner>>,
}

struct MemoryCacheInner {
    entries: HashMap<String, CacheEntry>,
    max_size: usize,
    current_size: usize,
    /// LRU order tracking (most recent at end)
    lru_order: Vec<String>,
}

impl MemoryCache {
    /// Create a new memory cache with the given max size in bytes
    pub fn new(max_size: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(MemoryCacheInner {
                entries: HashMap::new(),
                max_size,
                current_size: 0,
                lru_order: Vec::new(),
            })),
        }
    }

    /// Get a cached entry
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let mut inner = self.inner.lock().unwrap();
        
        // First check if exists and clone the data
        let data = inner.entries.get(key).map(|e| e.data.clone());
        
        if data.is_some() {
            // Now update access count
            if let Some(entry) = inner.entries.get_mut(key) {
                entry.access_count += 1;
            }
            
            // Move to end of LRU list
            if let Some(pos) = inner.lru_order.iter().position(|k| k == key) {
                inner.lru_order.remove(pos);
                inner.lru_order.push(key.to_string());
            }
        }
        
        data
    }

    /// Store an entry
    pub fn put(&self, key: &str, data: Vec<u8>) {
        let mut inner = self.inner.lock().unwrap();
        let data_size = data.len();

        // Don't cache if single item is larger than max size
        if data_size > inner.max_size {
            return;
        }

        // Evict until we have room
        while inner.current_size + data_size > inner.max_size && !inner.lru_order.is_empty() {
            let oldest_key = inner.lru_order.remove(0);
            if let Some(entry) = inner.entries.remove(&oldest_key) {
                inner.current_size -= entry.data.len();
            }
        }

        // Remove old entry if exists
        if let Some(old_entry) = inner.entries.remove(key) {
            inner.current_size -= old_entry.data.len();
            if let Some(pos) = inner.lru_order.iter().position(|k| k == key) {
                inner.lru_order.remove(pos);
            }
        }

        // Insert new entry
        inner.entries.insert(key.to_string(), CacheEntry {
            data,
            access_count: 1,
        });
        inner.current_size += data_size;
        inner.lru_order.push(key.to_string());
    }

    /// Check if key exists
    pub fn has(&self, key: &str) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.entries.contains_key(key)
    }

    /// Remove an entry
    pub fn remove(&self, key: &str) -> Option<Vec<u8>> {
        let mut inner = self.inner.lock().unwrap();
        
        if let Some(entry) = inner.entries.remove(key) {
            inner.current_size -= entry.data.len();
            if let Some(pos) = inner.lru_order.iter().position(|k| k == key) {
                inner.lru_order.remove(pos);
            }
            Some(entry.data)
        } else {
            None
        }
    }

    /// Clear all entries
    pub fn clear(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.entries.clear();
        inner.lru_order.clear();
        inner.current_size = 0;
    }

    /// Get current size in bytes
    pub fn size(&self) -> usize {
        let inner = self.inner.lock().unwrap();
        inner.current_size
    }

    /// Get number of entries
    pub fn len(&self) -> usize {
        let inner = self.inner.lock().unwrap();
        inner.entries.len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Clone for MemoryCache {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl Default for MemoryCache {
    fn default() -> Self {
        // Default to 256 MB
        Self::new(256 * 1024 * 1024)
    }
}

/// A two-tier cache combining memory and disk
pub struct TieredCache {
    memory: MemoryCache,
    disk: Option<super::DiskCache>,
}

impl TieredCache {
    /// Create a memory-only tiered cache
    pub fn memory_only(max_memory: usize) -> Self {
        Self {
            memory: MemoryCache::new(max_memory),
            disk: None,
        }
    }

    /// Create a tiered cache with both memory and disk
    pub fn with_disk(max_memory: usize, disk: super::DiskCache) -> Self {
        Self {
            memory: MemoryCache::new(max_memory),
            disk: Some(disk),
        }
    }

    /// Get a cached chunk, checking memory first, then disk
    pub fn get(&self, digest: &str) -> Option<Vec<u8>> {
        // Check memory first
        if let Some(data) = self.memory.get(digest) {
            return Some(data);
        }

        // Check disk
        if let Some(disk) = &self.disk {
            if let Ok(data) = disk.get(digest) {
                // Promote to memory cache
                self.memory.put(digest, data.clone());
                return Some(data);
            }
        }

        None
    }

    /// Store a chunk (writes to both tiers)
    pub fn put(&self, digest: &str, data: Vec<u8>) {
        // Store in memory
        self.memory.put(digest, data.clone());

        // Store on disk
        if let Some(disk) = &self.disk {
            let _ = disk.put(digest, &data);
        }
    }

    /// Check if cached in any tier
    pub fn has(&self, digest: &str) -> bool {
        if self.memory.has(digest) {
            return true;
        }
        
        if let Some(disk) = &self.disk {
            return disk.has(digest);
        }

        false
    }

    /// Remove from all tiers
    pub fn remove(&self, digest: &str) {
        self.memory.remove(digest);
        
        if let Some(disk) = &self.disk {
            let _ = disk.remove(digest);
        }
    }

    /// Clear all caches
    pub fn clear(&self) {
        self.memory.clear();
        
        if let Some(disk) = &self.disk {
            let _ = disk.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_cache_basic() {
        let cache = MemoryCache::new(1024);

        assert!(!cache.has("key1"));
        
        cache.put("key1", vec![1, 2, 3]);
        
        assert!(cache.has("key1"));
        assert_eq!(cache.get("key1"), Some(vec![1, 2, 3]));
        
        cache.remove("key1");
        assert!(!cache.has("key1"));
    }

    #[test]
    fn test_memory_cache_eviction() {
        // Cache that can hold ~10 bytes
        let cache = MemoryCache::new(10);

        cache.put("a", vec![1, 2, 3, 4]); // 4 bytes
        cache.put("b", vec![5, 6, 7, 8]); // 4 bytes (total 8)
        
        assert!(cache.has("a"));
        assert!(cache.has("b"));

        cache.put("c", vec![9, 10, 11, 12]); // 4 bytes, should evict "a"
        
        assert!(!cache.has("a")); // evicted
        assert!(cache.has("b"));
        assert!(cache.has("c"));
    }

    #[test]
    fn test_memory_cache_lru_order() {
        // Cache can hold 8 bytes max (2 entries of 4 bytes)
        let cache = MemoryCache::new(8);

        cache.put("a", vec![1, 2, 3, 4]); // 4 bytes
        cache.put("b", vec![5, 6, 7, 8]); // 4 bytes (total 8, at capacity)
        
        // Access "a" to make it more recent than "b"
        let _ = cache.get("a");
        
        // Adding "c" should evict "b" (oldest) not "a" (recently accessed)
        cache.put("c", vec![9, 10, 11, 12]); 
        
        assert!(cache.has("a"));
        assert!(!cache.has("b")); // evicted because it was least recently used
        assert!(cache.has("c"));
    }
}
