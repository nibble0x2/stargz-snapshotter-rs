//! eStargz reader for extracting TOC from compressed layers
//!
//! Handles decompression and TOC extraction from stargz blobs.

use flate2::read::GzDecoder;
use std::io::{self, Read, Seek, SeekFrom};
use thiserror::Error;

use super::toc::{Jtoc, parse_footer, FOOTER_SIZE, LEGACY_FOOTER_SIZE};

/// Errors that can occur when reading stargz files
#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("IO error: {0}")]
    Io(#[from] io::Error),

    #[error("Invalid footer: {0}")]
    InvalidFooter(String),

    #[error("JSON parse error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("Decompression error: {0}")]
    DecompressionError(String),

    #[error("TOC not found")]
    TocNotFound,

    #[error("Invalid stargz format")]
    InvalidFormat,
}

/// Reader for eStargz files
pub struct StargzReader<R> {
    reader: R,
    size: u64,
    toc: Option<Jtoc>,
    toc_offset: i64,
}

impl<R: Read + Seek> StargzReader<R> {
    /// Create a new StargzReader
    pub fn new(mut reader: R) -> Result<Self, ReaderError> {
        // Get file size
        let size = reader.seek(SeekFrom::End(0))?;
        
        Ok(Self {
            reader,
            size,
            toc: None,
            toc_offset: -1,
        })
    }

    /// Get the size of the underlying blob
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Read and parse the footer to find the TOC offset
    pub fn read_footer(&mut self) -> Result<(i64, i64), ReaderError> {
        // Read enough bytes to cover both footer formats
        let footer_read_size = (FOOTER_SIZE.max(LEGACY_FOOTER_SIZE) * 2) as usize;
        let read_start = self.size.saturating_sub(footer_read_size as u64);
        
        self.reader.seek(SeekFrom::Start(read_start))?;
        
        let mut footer = vec![0u8; footer_read_size.min(self.size as usize)];
        self.reader.read_exact(&mut footer)?;

        let (toc_offset, footer_size) = parse_footer(&footer)
            .map_err(|e| ReaderError::InvalidFooter(e.to_string()))?;

        self.toc_offset = toc_offset;
        Ok((toc_offset, footer_size))
    }

    /// Read and decompress the TOC
    pub fn read_toc(&mut self) -> Result<&Jtoc, ReaderError> {
        if self.toc.is_some() {
            return Ok(self.toc.as_ref().unwrap());
        }

        // Make sure we have the footer parsed
        if self.toc_offset < 0 {
            self.read_footer()?;
        }

        let toc_offset = self.toc_offset;
        if toc_offset < 0 {
            return Err(ReaderError::TocNotFound);
        }

        // Calculate TOC size (from offset to footer)
        let footer_size = FOOTER_SIZE; // Assume standard footer
        let toc_size = self.size as i64 - toc_offset - footer_size;
        
        if toc_size <= 0 {
            return Err(ReaderError::TocNotFound);
        }

        // Seek to TOC
        self.reader.seek(SeekFrom::Start(toc_offset as u64))?;

        // Read compressed TOC
        let mut compressed = vec![0u8; toc_size as usize];
        self.reader.read_exact(&mut compressed)?;

        // Try to decompress and parse
        let toc = self.decompress_and_parse_toc(&compressed)?;
        self.toc = Some(toc);

        Ok(self.toc.as_ref().unwrap())
    }

    /// Decompress gzip data and parse the TOC JSON
    fn decompress_and_parse_toc(&self, compressed: &[u8]) -> Result<Jtoc, ReaderError> {
        // The TOC is stored as a gzip-compressed tar archive containing stargz.index.json
        // We need to:
        // 1. Decompress the gzip stream
        // 2. Extract the tar entry
        // 3. Parse the JSON

        let mut decoder = GzDecoder::new(compressed);
        let mut decompressed = Vec::new();
        
        decoder.read_to_end(&mut decompressed)
            .map_err(|e| ReaderError::DecompressionError(e.to_string()))?;

        // The decompressed data is a tar archive
        // Find the stargz.index.json entry
        let json_data = extract_toc_from_tar(&decompressed)?;

        let toc = Jtoc::from_json(&json_data)?;
        Ok(toc)
    }

    /// Read a range of bytes from the underlying blob
    pub fn read_range(&mut self, offset: u64, size: usize) -> Result<Vec<u8>, ReaderError> {
        self.reader.seek(SeekFrom::Start(offset))?;
        let mut buf = vec![0u8; size];
        self.reader.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Decompress a chunk of file data
    pub fn decompress_chunk(&mut self, offset: u64, compressed_size: usize) -> Result<Vec<u8>, ReaderError> {
        let compressed = self.read_range(offset, compressed_size)?;
        
        let mut decoder = GzDecoder::new(compressed.as_slice());
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed)
            .map_err(|e| ReaderError::DecompressionError(e.to_string()))?;

        Ok(decompressed)
    }

    /// Get a reference to the parsed TOC (if available)
    pub fn toc(&self) -> Option<&Jtoc> {
        self.toc.as_ref()
    }
}

/// Extract stargz.index.json from a tar archive
fn extract_toc_from_tar(tar_data: &[u8]) -> Result<Vec<u8>, ReaderError> {
    // Simple tar parsing - tar header is 512 bytes
    const TAR_BLOCK_SIZE: usize = 512;
    const NAME_OFFSET: usize = 0;
    const NAME_SIZE: usize = 100;
    const SIZE_OFFSET: usize = 124;
    const SIZE_SIZE: usize = 12;

    let mut offset = 0;

    while offset + TAR_BLOCK_SIZE <= tar_data.len() {
        let header = &tar_data[offset..offset + TAR_BLOCK_SIZE];
        
        // Check for end of archive (all zeros)
        if header.iter().all(|&b| b == 0) {
            break;
        }

        // Extract filename
        let name_bytes = &header[NAME_OFFSET..NAME_OFFSET + NAME_SIZE];
        let name_end = name_bytes.iter().position(|&b| b == 0).unwrap_or(NAME_SIZE);
        let name = String::from_utf8_lossy(&name_bytes[..name_end]);

        // Extract file size (octal string)
        let size_bytes = &header[SIZE_OFFSET..SIZE_OFFSET + SIZE_SIZE];
        let size_str = String::from_utf8_lossy(size_bytes);
        let size_str = size_str.trim_matches(|c| c == '\0' || c == ' ');
        let file_size = usize::from_str_radix(size_str, 8).unwrap_or(0);

        // Move past header
        offset += TAR_BLOCK_SIZE;

        // Check if this is the TOC file
        if name.contains("stargz.index.json") {
            if offset + file_size <= tar_data.len() {
                return Ok(tar_data[offset..offset + file_size].to_vec());
            } else {
                return Err(ReaderError::InvalidFormat);
            }
        }

        // Skip file content (rounded up to block size)
        let blocks = (file_size + TAR_BLOCK_SIZE - 1) / TAR_BLOCK_SIZE;
        offset += blocks * TAR_BLOCK_SIZE;
    }

    Err(ReaderError::TocNotFound)
}

/// Async reader for remote stargz blobs
#[cfg(feature = "async")]
pub mod async_reader {
    use super::*;
    use crate::remote::BlobClient;

    /// Async reader for remote stargz blobs
    pub struct AsyncStargzReader {
        client: BlobClient,
        size: Option<u64>,
        toc: Option<Jtoc>,
        toc_offset: i64,
    }

    impl AsyncStargzReader {
        /// Create a new async reader
        pub fn new(client: BlobClient) -> Self {
            Self {
                client,
                size: None,
                toc: None,
                toc_offset: -1,
            }
        }

        /// Probe the blob and get its size
        pub async fn probe(&mut self) -> Result<u64, ReaderError> {
            let info = self.client.probe().await
                .map_err(|e| ReaderError::Io(io::Error::new(io::ErrorKind::Other, e.to_string())))?;
            
            let size = info.size.ok_or_else(|| {
                ReaderError::Io(io::Error::new(io::ErrorKind::Other, "Unknown blob size"))
            })?;
            
            self.size = Some(size);
            Ok(size)
        }

        /// Read the footer and get TOC offset
        pub async fn read_footer(&mut self) -> Result<(i64, i64), ReaderError> {
            let size = match self.size {
                Some(s) => s,
                None => self.probe().await?,
            };

            let footer_read_size = (FOOTER_SIZE.max(LEGACY_FOOTER_SIZE) * 2) as u64;
            let footer = self.client.fetch_tail(footer_read_size).await
                .map_err(|e| ReaderError::Io(io::Error::new(io::ErrorKind::Other, e.to_string())))?;

            let (toc_offset, footer_size) = parse_footer(&footer)
                .map_err(|e| ReaderError::InvalidFooter(e.to_string()))?;

            self.toc_offset = toc_offset;
            Ok((toc_offset, footer_size))
        }

        /// Read and parse the TOC
        pub async fn read_toc(&mut self) -> Result<&Jtoc, ReaderError> {
            if self.toc.is_some() {
                return Ok(self.toc.as_ref().unwrap());
            }

            if self.toc_offset < 0 {
                self.read_footer().await?;
            }

            let size = self.size.unwrap();
            let toc_offset = self.toc_offset;
            let footer_size = FOOTER_SIZE;
            let toc_size = size as i64 - toc_offset - footer_size;

            if toc_size <= 0 {
                return Err(ReaderError::TocNotFound);
            }

            let compressed = self.client.fetch_range(toc_offset as u64..(toc_offset + toc_size) as u64).await
                .map_err(|e| ReaderError::Io(io::Error::new(io::ErrorKind::Other, e.to_string())))?;

            // Decompress and parse
            let mut decoder = GzDecoder::new(compressed.as_slice());
            let mut decompressed = Vec::new();
            decoder.read_to_end(&mut decompressed)
                .map_err(|e| ReaderError::DecompressionError(e.to_string()))?;

            let json_data = extract_toc_from_tar(&decompressed)?;
            let toc = Jtoc::from_json(&json_data)?;
            
            self.toc = Some(toc);
            Ok(self.toc.as_ref().unwrap())
        }

        /// Fetch and decompress a chunk
        pub async fn fetch_chunk(&self, offset: u64, compressed_size: u64) -> Result<Vec<u8>, ReaderError> {
            let compressed = self.client.fetch_range(offset..offset + compressed_size).await
                .map_err(|e| ReaderError::Io(io::Error::new(io::ErrorKind::Other, e.to_string())))?;

            let mut decoder = GzDecoder::new(compressed.as_slice());
            let mut decompressed = Vec::new();
            decoder.read_to_end(&mut decompressed)
                .map_err(|e| ReaderError::DecompressionError(e.to_string()))?;

            Ok(decompressed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_extract_toc_from_tar() {
        // Create a minimal tar archive with stargz.index.json
        let json_content = br#"{"version":1,"entries":[]}"#;
        let mut tar_data = Vec::new();
        
        // Build tar header
        let mut header = [0u8; 512];
        let name = b"stargz.index.json";
        header[..name.len()].copy_from_slice(name);
        
        // File size in octal (26 bytes = 32 in octal)
        let size_str = format!("{:011o}\0", json_content.len());
        header[124..136].copy_from_slice(size_str.as_bytes());
        
        // File mode
        header[100..108].copy_from_slice(b"0000644\0");
        
        // Magic
        header[257..263].copy_from_slice(b"ustar\0");
        
        // Calculate checksum
        let checksum: u32 = header.iter().map(|&b| b as u32).sum();
        let checksum_str = format!("{:06o}\0 ", checksum);
        header[148..156].copy_from_slice(checksum_str.as_bytes());
        
        tar_data.extend_from_slice(&header);
        tar_data.extend_from_slice(json_content);
        
        // Pad to 512 byte boundary
        let padding = 512 - (json_content.len() % 512);
        if padding < 512 {
            tar_data.extend(vec![0u8; padding]);
        }
        
        // Two zero blocks to end archive
        tar_data.extend(vec![0u8; 1024]);

        let result = extract_toc_from_tar(&tar_data);
        assert!(result.is_ok());
        let extracted = result.unwrap();
        assert_eq!(extracted, json_content);
    }
}
