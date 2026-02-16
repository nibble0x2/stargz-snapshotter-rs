//! TOC (Table of Contents) parsing for eStargz format
//!
//! The TOC is a JSON object stored near the end of a stargz file that contains
//! metadata about all files in the archive.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Footer size for eStargz format (51 bytes)
/// 
/// 10 bytes  gzip header
/// 2  bytes  XLEN (length of Extra field) = 26
/// 2  bytes  Extra: SI1 = 'S', SI2 = 'G'
/// 2  bytes  Extra: LEN = 22
/// 22 bytes  Extra: subfield = "%016xSTARGZ" (offset)
/// 5  bytes  flate header
/// 8  bytes  gzip footer
pub const FOOTER_SIZE: i64 = 51;

/// Legacy footer size (47 bytes) for older stargz format
pub const LEGACY_FOOTER_SIZE: i64 = 47;

/// Name of the TOC JSON file within the tar archive
pub const TOC_TAR_NAME: &str = "stargz.index.json";

/// Annotation key for TOC digest
pub const TOC_JSON_DIGEST_ANNOTATION: &str = "containerd.io/snapshot/stargz/toc.digest";

/// Annotation for uncompressed size (used by containers/storage)
pub const STORE_UNCOMPRESSED_SIZE_ANNOTATION: &str = "io.containers.estargz.uncompressed-size";

/// Landmark indicating end of prefetch region
pub const PREFETCH_LANDMARK: &str = ".prefetch.landmark";

/// Landmark indicating no prefetch should occur
pub const NO_PREFETCH_LANDMARK: &str = ".no.prefetch.landmark";

/// JSON Table of Contents for an eStargz layer
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Jtoc {
    /// Version of the TOC format (currently 1)
    pub version: i32,
    /// List of entries in the archive
    pub entries: Vec<TocEntry>,
}

/// Entry type in the stargz archive
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryType {
    /// Directory
    Dir,
    /// Regular file
    Reg,
    /// Symbolic link
    Symlink,
    /// Hard link
    Hardlink,
    /// Character device
    Char,
    /// Block device
    Block,
    /// FIFO (named pipe)
    Fifo,
    /// Chunk of a large file (not the first chunk)
    Chunk,
}

impl Default for EntryType {
    fn default() -> Self {
        EntryType::Reg
    }
}

/// A single entry in the TOC
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TocEntry {
    /// File name (complete path stored in tar, not just base name)
    pub name: String,

    /// Entry type: dir, reg, symlink, hardlink, char, block, fifo, or chunk
    #[serde(rename = "type")]
    pub entry_type: EntryType,

    /// Logical file size (for regular files)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: i64,

    /// Modification time in RFC3339 format (UTC)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modtime: String,

    /// Link target (for symlinks and hardlinks)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link_name: String,

    /// Permission and mode bits
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mode: i64,

    /// User ID of owner
    #[serde(default, skip_serializing_if = "is_zero")]
    pub uid: i32,

    /// Group ID of owner
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gid: i32,

    /// Username of owner (may only be present for first entry with same UID)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_name: String,

    /// Group name of owner (may only be present for first entry with same GID)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group_name: String,

    /// Offset in stargz file to file's data bytes
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: i64,

    /// Uncompressed offset within the gzip stream starting at Offset
    /// Allows multiple payloads in one chunk with same Offset but different InnerOffset
    #[serde(default, skip_serializing_if = "is_zero")]
    pub inner_offset: i64,

    /// Major device number (for char/block devices)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dev_major: i32,

    /// Minor device number (for char/block devices)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dev_minor: i32,

    /// Extended attributes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xattrs: Option<HashMap<String, String>>,

    /// OCI checksum for regular file payload ("sha256:abcdef...")
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub digest: String,

    /// Offset within the file where this chunk starts (non-zero for chunks after first)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub chunk_offset: i64,

    /// Size of this chunk (0 means rest of file)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub chunk_size: i64,

    /// OCI digest of this chunk ("sha256:...")
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chunk_digest: String,
}

fn is_zero<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl TocEntry {
    /// Check if this entry contains file data (reg or chunk)
    pub fn is_data_type(&self) -> bool {
        matches!(self.entry_type, EntryType::Reg | EntryType::Chunk)
    }

    /// Check if this is a directory
    pub fn is_dir(&self) -> bool {
        self.entry_type == EntryType::Dir
    }

    /// Check if this is a regular file
    pub fn is_regular(&self) -> bool {
        self.entry_type == EntryType::Reg
    }

    /// Check if this is a symlink
    pub fn is_symlink(&self) -> bool {
        self.entry_type == EntryType::Symlink
    }

    /// Check if this is a hardlink  
    pub fn is_hardlink(&self) -> bool {
        self.entry_type == EntryType::Hardlink
    }

    /// Get the base name of this entry
    pub fn base_name(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or(&self.name)
    }

    /// Get the parent directory path
    pub fn parent_dir(&self) -> &str {
        match self.name.rfind('/') {
            Some(idx) => &self.name[..idx],
            None => "",
        }
    }
}

impl Jtoc {
    /// Parse TOC from JSON bytes
    pub fn from_json(data: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(data)
    }

    /// Serialize TOC to JSON
    pub fn to_json(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(self)
    }

    /// Serialize TOC to pretty JSON
    pub fn to_json_pretty(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec_pretty(self)
    }

    /// Get entry by path
    pub fn lookup(&self, path: &str) -> Option<&TocEntry> {
        let clean_path = clean_entry_name(path);
        self.entries.iter().find(|e| {
            e.entry_type != EntryType::Chunk && clean_entry_name(&e.name) == clean_path
        })
    }

    /// Get all chunks for a file
    pub fn get_chunks(&self, path: &str) -> Vec<&TocEntry> {
        let clean_path = clean_entry_name(path);
        self.entries
            .iter()
            .filter(|e| {
                e.is_data_type() && clean_entry_name(&e.name) == clean_path
            })
            .collect()
    }

    /// Find the chunk containing the given offset within a file
    pub fn chunk_for_offset(&self, path: &str, offset: i64) -> Option<&TocEntry> {
        let chunks = self.get_chunks(path);
        if chunks.is_empty() {
            return None;
        }
        
        // Single chunk case
        if chunks.len() == 1 {
            let chunk = chunks[0];
            if offset < chunk.chunk_size || (chunk.chunk_size == 0 && offset < chunk.size) {
                return Some(chunk);
            }
            return None;
        }

        // Multiple chunks - binary search
        for chunk in chunks {
            let chunk_end = if chunk.chunk_size > 0 {
                chunk.chunk_offset + chunk.chunk_size
            } else {
                chunk.size
            };
            
            if offset >= chunk.chunk_offset && offset < chunk_end {
                return Some(chunk);
            }
        }
        
        None
    }

    /// Iterate over all regular files
    pub fn files(&self) -> impl Iterator<Item = &TocEntry> {
        self.entries.iter().filter(|e| e.is_regular())
    }

    /// Iterate over all directories
    pub fn directories(&self) -> impl Iterator<Item = &TocEntry> {
        self.entries.iter().filter(|e| e.is_dir())
    }
}

/// Clean/normalize an entry name (remove leading ./ and /)
pub fn clean_entry_name(name: &str) -> &str {
    let name = name.trim_start_matches("./");
    let name = name.trim_start_matches('/');
    name.trim_end_matches('/')
}

/// Parse the footer of an eStargz blob to find the TOC offset
/// 
/// Returns (toc_offset, footer_size) on success
pub fn parse_footer(footer: &[u8]) -> Result<(i64, i64), FooterError> {
    // Try eStargz format first (51 bytes)
    if footer.len() >= FOOTER_SIZE as usize {
        if let Ok(offset) = parse_estargz_footer(&footer[footer.len() - FOOTER_SIZE as usize..]) {
            return Ok((offset, FOOTER_SIZE));
        }
    }

    // Try legacy format (47 bytes)
    if footer.len() >= LEGACY_FOOTER_SIZE as usize {
        if let Ok(offset) = parse_legacy_footer(&footer[footer.len() - LEGACY_FOOTER_SIZE as usize..]) {
            return Ok((offset, LEGACY_FOOTER_SIZE));
        }
    }

    Err(FooterError::InvalidFormat)
}

fn parse_estargz_footer(footer: &[u8]) -> Result<i64, FooterError> {
    // The footer is a valid gzip stream (51 bytes, NoCompression).
    // The TOC offset is encoded in the gzip Extra field as:
    //   SI1='S', SI2='G', LEN=22, DATA="%016xSTARGZ"
    //
    // Gzip header layout (RFC 1952):
    //   [0..2]   magic: 1f 8b
    //   [2]      method: 08 (deflate)
    //   [3]      flags (FLG) — bit 2 = FEXTRA
    //   [4..8]   mtime
    //   [8]      xfl
    //   [9]      os
    //   [10..12] XLEN (if FEXTRA set) — little-endian u16
    //   [12..]   extra field data

    if footer.len() < FOOTER_SIZE as usize {
        return Err(FooterError::TooShort);
    }

    // Verify gzip magic
    if footer[0] != 0x1f || footer[1] != 0x8b {
        return Err(FooterError::InvalidMagic);
    }

    // Check FEXTRA flag (bit 2 of flags byte at offset 3)
    let flags = footer[3];
    if flags & 0x04 == 0 {
        return Err(FooterError::InvalidMagic);
    }

    // Read XLEN (little-endian u16 at offset 10)
    let xlen = u16::from_le_bytes([footer[10], footer[11]]) as usize;
    if 12 + xlen > footer.len() {
        return Err(FooterError::TooShort);
    }

    // Parse extra field: SI1, SI2, LEN, subfield data
    let extra = &footer[12..12 + xlen];
    if extra.len() < 4 {
        return Err(FooterError::InvalidMagic);
    }

    let si1 = extra[0];
    let si2 = extra[1];
    if si1 != b'S' || si2 != b'G' {
        return Err(FooterError::InvalidMagic);
    }

    let slen = u16::from_le_bytes([extra[2], extra[3]]) as usize;
    if 4 + slen > extra.len() {
        return Err(FooterError::TooShort);
    }

    let subfield = &extra[4..4 + slen];
    // subfield = "%016xSTARGZ" (22 bytes: 16 hex + 6 "STARGZ")
    if subfield.len() < 22 {
        return Err(FooterError::InvalidMagic);
    }

    // Verify STARGZ magic at end
    if &subfield[16..22] != b"STARGZ" {
        return Err(FooterError::InvalidMagic);
    }

    // Parse the 16-char hex offset
    let hex_str = std::str::from_utf8(&subfield[..16])
        .map_err(|_| FooterError::InvalidMagic)?;
    let offset = i64::from_str_radix(hex_str, 16)
        .map_err(|_| FooterError::InvalidMagic)?;

    Ok(offset)
}

fn parse_legacy_footer(footer: &[u8]) -> Result<i64, FooterError> {
    // Legacy format (47 bytes) — same structure but slightly smaller gzip
    if footer.len() < LEGACY_FOOTER_SIZE as usize {
        return Err(FooterError::TooShort);
    }

    // Same gzip-based parsing as eStargz footer
    if footer[0] != 0x1f || footer[1] != 0x8b {
        return Err(FooterError::InvalidMagic);
    }

    let flags = footer[3];
    if flags & 0x04 == 0 {
        return Err(FooterError::InvalidMagic);
    }

    let xlen = u16::from_le_bytes([footer[10], footer[11]]) as usize;
    if 12 + xlen > footer.len() {
        return Err(FooterError::TooShort);
    }

    let extra = &footer[12..12 + xlen];
    if extra.len() < 22 {
        return Err(FooterError::InvalidMagic);
    }

    // Legacy format stores offset directly in extra without SI1/SI2 framing
    // Extra = "%016xSTARGZ" (22 bytes)
    if &extra[16..22] != b"STARGZ" {
        return Err(FooterError::InvalidMagic);
    }

    let hex_str = std::str::from_utf8(&extra[..16])
        .map_err(|_| FooterError::InvalidMagic)?;
    let offset = i64::from_str_radix(hex_str, 16)
        .map_err(|_| FooterError::InvalidMagic)?;

    Ok(offset)
}

/// Error parsing stargz footer
#[derive(Debug, Clone, thiserror::Error)]
pub enum FooterError {
    #[error("footer too short")]
    TooShort,
    #[error("invalid footer format")]
    InvalidFormat,
    #[error("invalid magic bytes")]
    InvalidMagic,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_minimal_toc() {
        let json = r#"{"version": 1, "entries": []}"#;
        let toc = Jtoc::from_json(json.as_bytes()).unwrap();
        assert_eq!(toc.version, 1);
        assert!(toc.entries.is_empty());
    }

    #[test]
    fn test_parse_toc_with_entries() {
        let json = r#"{
            "version": 1,
            "entries": [
                {
                    "name": "bin/",
                    "type": "dir",
                    "mode": 493
                },
                {
                    "name": "bin/hello",
                    "type": "reg",
                    "size": 1024,
                    "offset": 512,
                    "digest": "sha256:abc123"
                }
            ]
        }"#;
        
        let toc = Jtoc::from_json(json.as_bytes()).unwrap();
        assert_eq!(toc.version, 1);
        assert_eq!(toc.entries.len(), 2);
        
        let dir = &toc.entries[0];
        assert_eq!(dir.name, "bin/");
        assert!(dir.is_dir());
        
        let file = &toc.entries[1];
        assert_eq!(file.name, "bin/hello");
        assert!(file.is_regular());
        assert_eq!(file.size, 1024);
    }

    #[test]
    fn test_clean_entry_name() {
        assert_eq!(clean_entry_name("./foo/bar"), "foo/bar");
        assert_eq!(clean_entry_name("/foo/bar"), "foo/bar");
        assert_eq!(clean_entry_name("foo/bar/"), "foo/bar");
        assert_eq!(clean_entry_name("./"), "");
    }

    #[test]
    fn test_entry_base_name() {
        let entry = TocEntry {
            name: "foo/bar/baz.txt".to_string(),
            entry_type: EntryType::Reg,
            size: 0,
            modtime: String::new(),
            link_name: String::new(),
            mode: 0,
            uid: 0,
            gid: 0,
            user_name: String::new(),
            group_name: String::new(),
            offset: 0,
            inner_offset: 0,
            dev_major: 0,
            dev_minor: 0,
            xattrs: None,
            digest: String::new(),
            chunk_offset: 0,
            chunk_size: 0,
            chunk_digest: String::new(),
        };
        
        assert_eq!(entry.base_name(), "baz.txt");
        assert_eq!(entry.parent_dir(), "foo/bar");
    }
}
