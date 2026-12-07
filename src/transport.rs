use std::future::Future;

use serde_json::Value;

/// The error a [`Transport`] reports when a request never produced a response.
pub type TransportError = Box<dyn std::error::Error + Send + Sync>;

/// Sends the JSON `POST` requests Moamalat's API expects. Implement it with any HTTP client; the
/// `laravel` feature provides one built on Laravel for Rust's client.
pub trait Transport: Send + Sync {
    /// Post `body` as JSON to `url` and return the response, whatever its status.
    fn post_json(
        &self,
        url: &str,
        body: &Value,
    ) -> impl Future<Output = Result<HttpResponse, TransportError>> + Send;
}

/// A response's status and raw body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    status: u16,
    body: String,
}

impl HttpResponse {
    /// A response with `status` and `body`.
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
        }
    }

    /// The HTTP status code.
    #[must_use]
    pub fn status(&self) -> u16 {
        self.status
    }

    /// The raw body.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }
}
