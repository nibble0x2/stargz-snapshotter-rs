//! HTTP client for range requests

use reqwest::{header, Client, StatusCode};
use std::ops::Range;
use thiserror::Error;

/// Error type for remote operations
#[derive(Debug, Error)]
pub enum RemoteError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Server returned status {0}")]
    Status(StatusCode),

    #[error("Range request not supported")]
    RangeNotSupported,

    #[error("Invalid content range header")]
    InvalidContentRange,

    #[error("Blob not found")]
    NotFound,

    #[error("Authentication required")]
    AuthRequired,

    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
}

/// A client for fetching blob data with range request support
#[derive(Debug, Clone)]
pub struct BlobClient {
    client: Client,
    /// Base URL for the blob (full URL to the blob endpoint)
    url: String,
    /// Total size of the blob (if known)
    size: Option<u64>,
    /// Whether the server supports range requests
    supports_range: bool,
}

impl BlobClient {
    /// Create a new blob client for the given URL
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            client: Client::new(),
            url: url.into(),
            size: None,
            supports_range: true, // Assume true until proven otherwise
        }
    }

    /// Create a new blob client with a custom reqwest client
    pub fn with_client(client: Client, url: impl Into<String>) -> Self {
        Self {
            client,
            url: url.into(),
            size: None,
            supports_range: true,
        }
    }

    /// Get the blob URL
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Get the blob size if known
    pub fn size(&self) -> Option<u64> {
        self.size
    }

    /// Check if range requests are supported
    pub fn supports_range(&self) -> bool {
        self.supports_range
    }

    /// Probe the blob to get size and check range support
    pub async fn probe(&mut self) -> Result<BlobInfo, RemoteError> {
        let resp = self
            .client
            .head(&self.url)
            .send()
            .await?;

        match resp.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Err(RemoteError::NotFound),
            StatusCode::UNAUTHORIZED => return Err(RemoteError::AuthRequired),
            status => return Err(RemoteError::Status(status)),
        }

        // Get content length
        let size = resp
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok());

        self.size = size;

        // Check if range requests are supported
        let accept_ranges = resp
            .headers()
            .get(header::ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(|v| v != "none")
            .unwrap_or(false);

        self.supports_range = accept_ranges;

        // Try to get content type
        let content_type = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        // Get digest if available (Docker-Content-Digest header)
        let digest = resp
            .headers()
            .get("Docker-Content-Digest")
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        Ok(BlobInfo {
            size,
            content_type,
            digest,
            supports_range: self.supports_range,
        })
    }

    /// Fetch a range of bytes from the blob
    pub async fn fetch_range(&self, range: Range<u64>) -> Result<Vec<u8>, RemoteError> {
        if !self.supports_range {
            return Err(RemoteError::RangeNotSupported);
        }

        let range_header = format!("bytes={}-{}", range.start, range.end - 1);

        let resp = self
            .client
            .get(&self.url)
            .header(header::RANGE, range_header)
            .send()
            .await?;

        match resp.status() {
            StatusCode::PARTIAL_CONTENT => {}
            StatusCode::OK => {
                // Server might not support range requests after all
                // This is okay for small requests, but not ideal
            }
            StatusCode::NOT_FOUND => return Err(RemoteError::NotFound),
            StatusCode::UNAUTHORIZED => return Err(RemoteError::AuthRequired),
            StatusCode::RANGE_NOT_SATISFIABLE => return Err(RemoteError::RangeNotSupported),
            status => return Err(RemoteError::Status(status)),
        }

        let bytes = resp.bytes().await?;
        Ok(bytes.to_vec())
    }

    /// Fetch bytes from the end of the blob (useful for footer)
    pub async fn fetch_tail(&self, size: u64) -> Result<Vec<u8>, RemoteError> {
        if !self.supports_range {
            return Err(RemoteError::RangeNotSupported);
        }

        let range_header = format!("bytes=-{}", size);

        let resp = self
            .client
            .get(&self.url)
            .header(header::RANGE, range_header)
            .send()
            .await?;

        match resp.status() {
            StatusCode::PARTIAL_CONTENT | StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Err(RemoteError::NotFound),
            StatusCode::UNAUTHORIZED => return Err(RemoteError::AuthRequired),
            status => return Err(RemoteError::Status(status)),
        }

        let bytes = resp.bytes().await?;
        Ok(bytes.to_vec())
    }

    /// Fetch the entire blob (use with caution for large blobs)
    pub async fn fetch_all(&self) -> Result<Vec<u8>, RemoteError> {
        let resp = self.client.get(&self.url).send().await?;

        match resp.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Err(RemoteError::NotFound),
            StatusCode::UNAUTHORIZED => return Err(RemoteError::AuthRequired),
            status => return Err(RemoteError::Status(status)),
        }

        let bytes = resp.bytes().await?;
        Ok(bytes.to_vec())
    }
}

/// Information about a remote blob
#[derive(Debug, Clone)]
pub struct BlobInfo {
    /// Size in bytes (if known)
    pub size: Option<u64>,
    /// Content type
    pub content_type: Option<String>,
    /// Digest (from Docker-Content-Digest header)
    pub digest: Option<String>,
    /// Whether range requests are supported
    pub supports_range: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blob_client_creation() {
        let client = BlobClient::new("https://example.com/v2/repo/blobs/sha256:abc123");
        assert_eq!(client.url(), "https://example.com/v2/repo/blobs/sha256:abc123");
        assert!(client.supports_range());
        assert!(client.size().is_none());
    }
}
