//! HTTP API server for the daemon
//!
//! Provides a simple REST API for managing layers.

use std::sync::Arc;

use super::{DaemonConfig, LayerManager};

/// HTTP server for the daemon API
pub struct Server {
    config: DaemonConfig,
    layer_manager: Arc<LayerManager>,
}

impl Server {
    /// Create a new server
    pub fn new(config: DaemonConfig, layer_manager: LayerManager) -> Self {
        Self {
            config,
            layer_manager: Arc::new(layer_manager),
        }
    }

    /// Get the layer manager
    pub fn layer_manager(&self) -> &LayerManager {
        &self.layer_manager
    }

    /// Start the HTTP server (placeholder)
    pub async fn run(&self) -> Result<(), ServerError> {
        // TODO: Implement actual HTTP server using axum or similar
        
        if let Some(addr) = &self.config.daemon.http_address {
            tracing::info!("Would start HTTP server on {}", addr);
        }

        // For now, just return success
        Ok(())
    }
}

/// Server errors
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Bind error: {0}")]
    Bind(String),
}

/// API response types
pub mod api {
    use serde::{Deserialize, Serialize};

    /// Health check response
    #[derive(Debug, Serialize, Deserialize)]
    pub struct HealthResponse {
        pub status: String,
        pub version: String,
    }

    /// Layer list response
    #[derive(Debug, Serialize, Deserialize)]
    pub struct LayerListResponse {
        pub layers: Vec<LayerResponse>,
    }

    /// Single layer response
    #[derive(Debug, Serialize, Deserialize)]
    pub struct LayerResponse {
        pub digest: String,
        pub state: String,
        pub registry: String,
        pub repository: String,
        pub size: u64,
        pub ref_count: u32,
    }

    /// Prepare layer request
    #[derive(Debug, Serialize, Deserialize)]
    pub struct PrepareRequest {
        pub digest: String,
        pub registry: String,
        pub repository: String,
    }

    /// Error response
    #[derive(Debug, Serialize, Deserialize)]
    pub struct ErrorResponse {
        pub error: String,
        pub code: String,
    }
}

/*
Example API endpoints (to be implemented):

GET  /v1/health
    -> HealthResponse

GET  /v1/layers
    -> LayerListResponse

POST /v1/layers
    <- PrepareRequest
    -> LayerResponse

GET  /v1/layers/{digest}
    -> LayerResponse

DELETE /v1/layers/{digest}
    -> 204 No Content

GET  /v1/layers/{digest}/mount
    -> { "mount_point": "/var/lib/stargz/layers/sha256_abc123" }

GET  /v1/metrics
    -> Prometheus format metrics
*/
