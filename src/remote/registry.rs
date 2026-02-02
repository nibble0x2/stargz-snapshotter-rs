//! Container registry client
//!
//! Handles authentication and blob URL construction for container registries.

use reqwest::{header, Client, StatusCode};
use serde::Deserialize;
use thiserror::Error;

use super::client::BlobClient;

/// Error type for registry operations
#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Invalid image reference: {0}")]
    InvalidReference(String),

    #[error("Authentication failed")]
    AuthFailed,

    #[error("Manifest not found")]
    ManifestNotFound,

    #[error("Layer not found: {0}")]
    LayerNotFound(String),

    #[error("Unsupported registry: {0}")]
    UnsupportedRegistry(String),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// A parsed image reference (e.g., "docker.io/library/alpine:latest")
#[derive(Debug, Clone)]
pub struct ImageReference {
    /// Registry host (e.g., "registry-1.docker.io")
    pub registry: String,
    /// Repository name (e.g., "library/alpine")
    pub repository: String,
    /// Tag or digest
    pub reference: String,
    /// Whether reference is a digest
    pub is_digest: bool,
}

impl ImageReference {
    /// Parse an image reference string
    pub fn parse(reference: &str) -> Result<Self, RegistryError> {
        let reference = reference.trim();
        
        // Split off the tag/digest
        let (name, tag_or_digest, is_digest) = if let Some(at_pos) = reference.rfind('@') {
            (&reference[..at_pos], &reference[at_pos + 1..], true)
        } else if let Some(colon_pos) = reference.rfind(':') {
            // Make sure this colon isn't part of a port number
            let after_colon = &reference[colon_pos + 1..];
            if after_colon.contains('/') {
                // Colon was part of registry:port
                (reference, "latest", false)
            } else {
                (&reference[..colon_pos], after_colon, false)
            }
        } else {
            (reference, "latest", false)
        };

        // Split registry and repository
        let (registry, repository) = if let Some(slash_pos) = name.find('/') {
            let potential_registry = &name[..slash_pos];
            // Check if it looks like a registry (has a dot or is localhost)
            if potential_registry.contains('.') 
                || potential_registry.contains(':')
                || potential_registry == "localhost" 
            {
                (potential_registry, &name[slash_pos + 1..])
            } else {
                // No registry specified, use Docker Hub
                ("docker.io", name)
            }
        } else {
            // Single component like "alpine" -> docker.io/library/alpine
            ("docker.io", name)
        };

        // Normalize Docker Hub
        let registry = match registry {
            "docker.io" => "registry-1.docker.io",
            other => other,
        };

        // Add "library/" prefix for Docker Hub official images
        let repository = if registry == "registry-1.docker.io" && !repository.contains('/') {
            format!("library/{}", repository)
        } else {
            repository.to_string()
        };

        Ok(Self {
            registry: registry.to_string(),
            repository,
            reference: tag_or_digest.to_string(),
            is_digest,
        })
    }

    /// Get the full image string
    pub fn full_name(&self) -> String {
        let ref_sep = if self.is_digest { "@" } else { ":" };
        format!("{}/{}{}{}", self.registry, self.repository, ref_sep, self.reference)
    }
}

/// Token response from registry authentication
#[derive(Debug, Deserialize)]
struct TokenResponse {
    token: Option<String>,
    access_token: Option<String>,
}

/// A client for interacting with container registries
#[derive(Debug, Clone)]
pub struct RegistryClient {
    client: Client,
    /// Cached authentication token
    token: Option<String>,
}

impl RegistryClient {
    /// Create a new registry client
    pub fn new() -> Self {
        Self {
            client: Client::new(),
            token: None,
        }
    }

    /// Create a new registry client with a custom reqwest client
    pub fn with_client(client: Client) -> Self {
        Self {
            client,
            token: None,
        }
    }

    /// Authenticate with a registry (anonymous auth)
    pub async fn authenticate(&mut self, image: &ImageReference) -> Result<(), RegistryError> {
        // First, try to access the manifest to see if auth is needed
        let manifest_url = format!(
            "https://{}/v2/{}/manifests/{}",
            image.registry, image.repository, image.reference
        );

        let resp = self.client.head(&manifest_url).send().await?;

        if resp.status() == StatusCode::OK {
            // No auth needed
            return Ok(());
        }

        if resp.status() != StatusCode::UNAUTHORIZED {
            return Err(RegistryError::AuthFailed);
        }

        // Parse WWW-Authenticate header to get token endpoint
        let www_auth = resp
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
            .ok_or(RegistryError::AuthFailed)?;

        let token = self.fetch_token(www_auth, &image.repository).await?;
        self.token = Some(token);

        Ok(())
    }

    async fn fetch_token(&self, www_auth: &str, scope_repo: &str) -> Result<String, RegistryError> {
        // Parse Bearer realm="...",service="...",scope="..."
        let mut realm = None;
        let mut service = None;

        for part in www_auth.trim_start_matches("Bearer ").split(',') {
            let part = part.trim();
            if let Some(value) = part.strip_prefix("realm=\"") {
                realm = Some(value.trim_end_matches('"'));
            } else if let Some(value) = part.strip_prefix("service=\"") {
                service = Some(value.trim_end_matches('"'));
            }
        }

        let realm = realm.ok_or(RegistryError::AuthFailed)?;

        // Build token request URL
        let mut url = format!("{}?scope=repository:{}:pull", realm, scope_repo);
        if let Some(svc) = service {
            url.push_str(&format!("&service={}", svc));
        }

        let resp = self.client.get(&url).send().await?;

        if !resp.status().is_success() {
            return Err(RegistryError::AuthFailed);
        }

        let token_resp: TokenResponse = resp.json().await?;
        token_resp
            .token
            .or(token_resp.access_token)
            .ok_or(RegistryError::AuthFailed)
    }

    /// Get a blob client for a specific layer
    pub fn blob_client(&self, image: &ImageReference, digest: &str) -> BlobClient {
        let url = format!(
            "https://{}/v2/{}/blobs/{}",
            image.registry, image.repository, digest
        );

        if let Some(token) = &self.token {
            let http_client = Client::builder()
                .default_headers({
                    let mut headers = header::HeaderMap::new();
                    headers.insert(
                        header::AUTHORIZATION,
                        header::HeaderValue::from_str(&format!("Bearer {}", token)).unwrap(),
                    );
                    headers
                })
                .build()
                .unwrap_or_default();
            BlobClient::with_client(http_client, url)
        } else {
            BlobClient::new(url)
        }
    }

    /// Fetch manifest for an image
    pub async fn fetch_manifest(&self, image: &ImageReference) -> Result<serde_json::Value, RegistryError> {
        let url = format!(
            "https://{}/v2/{}/manifests/{}",
            image.registry, image.repository, image.reference
        );

        let mut req = self.client.get(&url);
        
        // Add auth header if we have a token
        if let Some(token) = &self.token {
            req = req.header(header::AUTHORIZATION, format!("Bearer {}", token));
        }

        // Request multiple manifest types
        req = req.header(
            header::ACCEPT,
            "application/vnd.docker.distribution.manifest.v2+json, \
             application/vnd.oci.image.manifest.v1+json, \
             application/vnd.docker.distribution.manifest.list.v2+json, \
             application/vnd.oci.image.index.v1+json"
        );

        let resp = req.send().await?;

        match resp.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Err(RegistryError::ManifestNotFound),
            StatusCode::UNAUTHORIZED => return Err(RegistryError::AuthFailed),
            _ => return Err(RegistryError::ManifestNotFound),
        }

        let manifest: serde_json::Value = resp.json().await?;
        Ok(manifest)
    }

    /// Get layer digests from a manifest
    pub fn get_layer_digests(manifest: &serde_json::Value) -> Vec<String> {
        let mut digests = Vec::new();

        // Try OCI/Docker manifest format
        if let Some(layers) = manifest.get("layers").and_then(|l| l.as_array()) {
            for layer in layers {
                if let Some(digest) = layer.get("digest").and_then(|d| d.as_str()) {
                    digests.push(digest.to_string());
                }
            }
        }

        // Try manifest list format (would need to fetch specific manifest)
        // This is a simplified version - full implementation would recurse

        digests
    }
}

impl Default for RegistryClient {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_reference() {
        let ref1 = ImageReference::parse("alpine").unwrap();
        assert_eq!(ref1.registry, "registry-1.docker.io");
        assert_eq!(ref1.repository, "library/alpine");
        assert_eq!(ref1.reference, "latest");
        assert!(!ref1.is_digest);
    }

    #[test]
    fn test_parse_tagged_reference() {
        let ref1 = ImageReference::parse("alpine:3.18").unwrap();
        assert_eq!(ref1.registry, "registry-1.docker.io");
        assert_eq!(ref1.repository, "library/alpine");
        assert_eq!(ref1.reference, "3.18");
    }

    #[test]
    fn test_parse_with_namespace() {
        let ref1 = ImageReference::parse("myuser/myimage:v1").unwrap();
        assert_eq!(ref1.registry, "registry-1.docker.io");
        assert_eq!(ref1.repository, "myuser/myimage");
        assert_eq!(ref1.reference, "v1");
    }

    #[test]
    fn test_parse_custom_registry() {
        let ref1 = ImageReference::parse("ghcr.io/owner/repo:tag").unwrap();
        assert_eq!(ref1.registry, "ghcr.io");
        assert_eq!(ref1.repository, "owner/repo");
        assert_eq!(ref1.reference, "tag");
    }

    #[test]
    fn test_parse_digest_reference() {
        let ref1 = ImageReference::parse("alpine@sha256:abc123").unwrap();
        assert_eq!(ref1.registry, "registry-1.docker.io");
        assert_eq!(ref1.repository, "library/alpine");
        assert_eq!(ref1.reference, "sha256:abc123");
        assert!(ref1.is_digest);
    }

    #[test]
    fn test_parse_registry_with_port() {
        let ref1 = ImageReference::parse("localhost:5000/myimage:latest").unwrap();
        assert_eq!(ref1.registry, "localhost:5000");
        assert_eq!(ref1.repository, "myimage");
        assert_eq!(ref1.reference, "latest");
    }
}
