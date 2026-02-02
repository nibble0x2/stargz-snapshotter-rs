//! TOC (Table of Contents) parsing for eStargz format
//!
//! The TOC is a JSON object at the end of a stargz file that contains
//! metadata about all files in the archive.

use serde::{Deserialize, Serialize};

/// Table of Contents for an eStargz layer
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Toc {
    /// Version of the TOC format
    pub version: i32,
    /// List of entries in the archive
    pub entries: Vec<TocEntry>,
}

/// A single entry in the TOC
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TocEntry {
    /// File name (path within the archive)
    pub name: String,
    /// Entry type: "reg", "dir", "symlink", "hardlink", "char", "block", "fifo"
    #[serde(rename = "type")]
    pub entry_type: String,
    /// File size (for regular files)
    #[serde(default)]
    pub size: u64,
    /// Link target (for symlinks and hardlinks)
    #[serde(default)]
    pub link_name: String,
    /// File mode/permissions
    #[serde(default)]
    pub mode: u32,
    /// User ID
    #[serde(default)]
    pub uid: u32,
    /// Group ID
    #[serde(default)]
    pub gid: u32,
    /// Modification time (RFC3339)
    #[serde(default)]
    pub mod_time: String,
    /// Offset of file data within the stargz
    #[serde(default)]
    pub offset: u64,
    /// Device major number (for char/block devices)
    #[serde(default)]
    pub dev_major: u32,
    /// Device minor number (for char/block devices)
    #[serde(default)]
    pub dev_minor: u32,
    /// Number of links
    #[serde(default)]
    pub num_link: u32,
    /// Xattrs
    #[serde(default)]
    pub xattrs: Option<std::collections::HashMap<String, String>>,
    /// Digest of uncompressed content
    #[serde(default)]
    pub digest: String,
    /// Chunk offset (for chunked files)
    #[serde(default)]
    pub chunk_offset: u64,
    /// Chunk size
    #[serde(default)]
    pub chunk_size: u64,
    /// Chunk digest
    #[serde(default)]
    pub chunk_digest: String,
}

impl Toc {
    /// Parse TOC from JSON bytes
    pub fn from_json(data: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_minimal_toc() {
        let json = r#"{"version": 1, "entries": []}"#;
        let toc = Toc::from_json(json.as_bytes()).unwrap();
        assert_eq!(toc.version, 1);
        assert!(toc.entries.is_empty());
    }
}
