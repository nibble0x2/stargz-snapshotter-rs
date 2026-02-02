//! FUSE filesystem implementation using fuser crate
//!
//! This is only compiled when the `fuse` feature is enabled.

use fuser::{
    FileAttr, FileType, Filesystem, MountOption, ReplyAttr, ReplyData, ReplyDirectory,
    ReplyEntry, Request, FUSE_ROOT_ID,
};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;

use crate::cache::TieredCache;
use crate::estargz::{EntryType, Jtoc, TocEntry};

/// Error type for FUSE operations
#[derive(Debug, Error)]
pub enum FuseError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("FUSE error: {0}")]
    Fuse(String),

    #[error("Entry not found: {0}")]
    NotFound(String),

    #[error("Permission denied")]
    PermissionDenied,
}

/// Configuration for the FUSE filesystem
#[derive(Debug, Clone)]
pub struct FuseConfig {
    /// Mount point path
    pub mount_point: PathBuf,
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
            mount_point: PathBuf::from("/tmp/stargz"),
            allow_other: false,
            read_only: true,
            direct_io: false,
            foreground: true,
        }
    }
}

impl FuseConfig {
    /// Create config with a specific mount point
    pub fn with_mount_point(mount_point: impl Into<PathBuf>) -> Self {
        Self {
            mount_point: mount_point.into(),
            ..Default::default()
        }
    }
}

/// FUSE filesystem for stargz layers
pub struct StargzFuse {
    config: FuseConfig,
    toc: Arc<Jtoc>,
    cache: Arc<TieredCache>,
    /// Inode to path mapping
    inode_map: Arc<RwLock<HashMap<u64, String>>>,
    /// Path to inode mapping
    path_map: Arc<RwLock<HashMap<String, u64>>>,
    /// Next available inode
    next_inode: Arc<RwLock<u64>>,
}

impl StargzFuse {
    /// Create a new FUSE filesystem
    pub fn new(config: FuseConfig, toc: Jtoc, cache: TieredCache) -> Self {
        let mut fs = Self {
            config,
            toc: Arc::new(toc),
            cache: Arc::new(cache),
            inode_map: Arc::new(RwLock::new(HashMap::new())),
            path_map: Arc::new(RwLock::new(HashMap::new())),
            next_inode: Arc::new(RwLock::new(FUSE_ROOT_ID + 1)),
        };
        fs.build_inode_map();
        fs
    }

    /// Build the inode mapping from TOC entries
    fn build_inode_map(&mut self) {
        let mut inode_map = self.inode_map.write().unwrap();
        let mut path_map = self.path_map.write().unwrap();
        let mut next_inode = self.next_inode.write().unwrap();

        // Root directory
        inode_map.insert(FUSE_ROOT_ID, String::new());
        path_map.insert(String::new(), FUSE_ROOT_ID);

        // All entries
        for entry in &self.toc.entries {
            if entry.entry_type == EntryType::Chunk {
                continue; // Chunks share inode with parent file
            }

            let path = clean_path(&entry.name);
            if !path_map.contains_key(&path) {
                let inode = *next_inode;
                *next_inode += 1;
                inode_map.insert(inode, path.clone());
                path_map.insert(path, inode);
            }
        }
    }

    /// Get the mount point
    pub fn mount_point(&self) -> &Path {
        &self.config.mount_point
    }

    /// Mount the filesystem
    pub fn mount(self) -> Result<FuseSession, FuseError> {
        // Create mount point if it doesn't exist
        std::fs::create_dir_all(&self.config.mount_point)?;

        // Build mount options
        let mut options = vec![
            MountOption::FSName("stargz".to_string()),
            MountOption::Subtype("stargz".to_string()),
        ];

        if self.config.read_only {
            options.push(MountOption::RO);
        }
        if self.config.allow_other {
            options.push(MountOption::AllowOther);
        }

        let mount_point = self.config.mount_point.clone();
        let session = fuser::spawn_mount2(self, &mount_point, &options)
            .map_err(|e| FuseError::Fuse(e.to_string()))?;

        Ok(FuseSession { 
            session,
            mount_point,
        })
    }

    /// Check if FUSE is available
    pub fn is_available() -> bool {
        true // If this code compiles, fuse is available
    }

    /// Get entry by inode
    fn get_entry_by_inode(&self, inode: u64) -> Option<&TocEntry> {
        let inode_map = self.inode_map.read().unwrap();
        let path = inode_map.get(&inode)?;
        self.get_entry_by_path(path)
    }

    /// Get entry by path
    fn get_entry_by_path(&self, path: &str) -> Option<&TocEntry> {
        let clean = clean_path(path);
        if clean.is_empty() {
            // Return a synthetic root entry
            return None;
        }
        self.toc.entries.iter().find(|e| {
            e.entry_type != EntryType::Chunk && clean_path(&e.name) == clean
        })
    }

    /// Get inode for path
    fn get_inode(&self, path: &str) -> Option<u64> {
        let path_map = self.path_map.read().unwrap();
        path_map.get(&clean_path(path)).copied()
    }

    /// Convert TOC entry to file attributes
    fn entry_to_attr(&self, entry: &TocEntry, inode: u64) -> FileAttr {
        let kind = match entry.entry_type {
            EntryType::Dir => FileType::Directory,
            EntryType::Symlink => FileType::Symlink,
            EntryType::Char => FileType::CharDevice,
            EntryType::Block => FileType::BlockDevice,
            EntryType::Fifo => FileType::NamedPipe,
            _ => FileType::RegularFile,
        };

        let perm = (entry.mode as u16) & 0o7777;
        let nlink = if entry.entry_type == EntryType::Dir { 2 } else { 1 };

        FileAttr {
            ino: inode,
            size: entry.size as u64,
            blocks: (entry.size as u64 + 511) / 512,
            atime: UNIX_EPOCH,
            mtime: UNIX_EPOCH,
            ctime: UNIX_EPOCH,
            crtime: UNIX_EPOCH,
            kind,
            perm,
            nlink,
            uid: entry.uid as u32,
            gid: entry.gid as u32,
            rdev: 0,
            blksize: 4096,
            flags: 0,
        }
    }

    /// Get root directory attributes
    fn root_attr(&self) -> FileAttr {
        FileAttr {
            ino: FUSE_ROOT_ID,
            size: 0,
            blocks: 0,
            atime: UNIX_EPOCH,
            mtime: UNIX_EPOCH,
            ctime: UNIX_EPOCH,
            crtime: UNIX_EPOCH,
            kind: FileType::Directory,
            perm: 0o755,
            nlink: 2,
            uid: 0,
            gid: 0,
            rdev: 0,
            blksize: 4096,
            flags: 0,
        }
    }
}

impl Filesystem for StargzFuse {
    fn lookup(&mut self, _req: &Request, parent: u64, name: &OsStr, reply: ReplyEntry) {
        let name_str = name.to_string_lossy();
        
        // Get parent path
        let parent_path = {
            let inode_map = self.inode_map.read().unwrap();
            match inode_map.get(&parent) {
                Some(p) => p.clone(),
                None => {
                    reply.error(libc::ENOENT);
                    return;
                }
            }
        };

        // Build child path
        let child_path = if parent_path.is_empty() {
            name_str.to_string()
        } else {
            format!("{}/{}", parent_path, name_str)
        };

        // Look up the entry
        if let Some(entry) = self.get_entry_by_path(&child_path) {
            if let Some(inode) = self.get_inode(&child_path) {
                let attr = self.entry_to_attr(entry, inode);
                reply.entry(&Duration::from_secs(1), &attr, 0);
                return;
            }
        }

        reply.error(libc::ENOENT);
    }

    fn getattr(&mut self, _req: &Request, ino: u64, _fh: Option<u64>, reply: ReplyAttr) {
        if ino == FUSE_ROOT_ID {
            reply.attr(&Duration::from_secs(1), &self.root_attr());
            return;
        }

        if let Some(entry) = self.get_entry_by_inode(ino) {
            let attr = self.entry_to_attr(entry, ino);
            reply.attr(&Duration::from_secs(1), &attr);
        } else {
            reply.error(libc::ENOENT);
        }
    }

    fn read(
        &mut self,
        _req: &Request,
        ino: u64,
        _fh: u64,
        offset: i64,
        size: u32,
        _flags: i32,
        _lock_owner: Option<u64>,
        reply: ReplyData,
    ) {
        // TODO: Implement actual file reading with chunk fetching
        // For now, return zeros as placeholder
        let data = vec![0u8; size as usize];
        reply.data(&data);
    }

    fn readdir(
        &mut self,
        _req: &Request,
        ino: u64,
        _fh: u64,
        offset: i64,
        mut reply: ReplyDirectory,
    ) {
        let dir_path = {
            let inode_map = self.inode_map.read().unwrap();
            match inode_map.get(&ino) {
                Some(p) => p.clone(),
                None => {
                    reply.error(libc::ENOENT);
                    return;
                }
            }
        };

        let mut entries = vec![
            (ino, FileType::Directory, "."),
            (ino, FileType::Directory, ".."),
        ];

        // Find children of this directory
        let dir_prefix = if dir_path.is_empty() {
            String::new()
        } else {
            format!("{}/", dir_path)
        };

        for entry in &self.toc.entries {
            if entry.entry_type == EntryType::Chunk {
                continue;
            }

            let entry_path = clean_path(&entry.name);
            
            // Check if this is a direct child
            let is_child = if dir_path.is_empty() {
                !entry_path.contains('/')
            } else {
                entry_path.starts_with(&dir_prefix) 
                    && !entry_path[dir_prefix.len()..].contains('/')
            };

            if is_child && !entry_path.is_empty() {
                let child_name = if dir_path.is_empty() {
                    &entry_path
                } else {
                    &entry_path[dir_prefix.len()..]
                };

                if let Some(child_inode) = self.get_inode(&entry_path) {
                    let kind = match entry.entry_type {
                        EntryType::Dir => FileType::Directory,
                        EntryType::Symlink => FileType::Symlink,
                        _ => FileType::RegularFile,
                    };
                    entries.push((child_inode, kind, child_name));
                }
            }
        }

        // Apply offset and add entries
        for (i, (inode, kind, name)) in entries.iter().enumerate().skip(offset as usize) {
            if reply.add(*inode, (i + 1) as i64, *kind, name) {
                break;
            }
        }

        reply.ok();
    }

    fn readlink(&mut self, _req: &Request, ino: u64, reply: ReplyData) {
        if let Some(entry) = self.get_entry_by_inode(ino) {
            if entry.entry_type == EntryType::Symlink {
                reply.data(entry.link_name.as_bytes());
                return;
            }
        }
        reply.error(libc::EINVAL);
    }
}

/// Clean path by removing leading/trailing slashes and ./
fn clean_path(path: &str) -> String {
    path.trim_start_matches("./")
        .trim_start_matches('/')
        .trim_end_matches('/')
        .to_string()
}

/// Handle for an active FUSE session
pub struct FuseSession {
    session: fuser::BackgroundSession,
    mount_point: PathBuf,
}

impl FuseSession {
    /// Wait for the session to end
    pub fn wait(self) -> Result<(), FuseError> {
        self.session.join();
        Ok(())
    }

    /// Unmount and end the session
    pub fn unmount(self) -> Result<(), FuseError> {
        drop(self.session);
        Ok(())
    }

    /// Get the mount point
    pub fn mount_point(&self) -> &Path {
        &self.mount_point
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_path() {
        assert_eq!(clean_path("./foo/bar"), "foo/bar");
        assert_eq!(clean_path("/foo/bar/"), "foo/bar");
        assert_eq!(clean_path("foo"), "foo");
    }
}
