use laravel::http::client;
use serde_json::Value;

use crate::{HttpResponse, Transport, TransportError};

/// Sends Moamalat requests through Laravel for Rust's HTTP client, so `client::fake()` answers
/// them in tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct LaravelTransport;

impl Transport for LaravelTransport {
    async fn post_json(&self, url: &str, body: &Value) -> Result<HttpResponse, TransportError> {
        let response = client::post(url).json(body).await?;

        Ok(HttpResponse::new(
            response.status().as_u16(),
            response.text(),
        ))
    }
}
