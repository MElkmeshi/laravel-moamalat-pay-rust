#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use moamalat_pay::{HttpResponse, Transport, TransportError};
use serde_json::Value;

#[derive(Clone, Default)]
pub struct FakeTransport {
    responses: Arc<Mutex<VecDeque<Result<HttpResponse, String>>>>,
    sent: Arc<Mutex<Vec<(String, Value)>>>,
}

impl FakeTransport {
    pub fn respond(self, status: u16, body: &Value) -> Self {
        self.responses
            .lock()
            .unwrap()
            .push_back(Ok(HttpResponse::new(status, body.to_string())));
        self
    }

    pub fn respond_raw(self, status: u16, body: &str) -> Self {
        self.responses
            .lock()
            .unwrap()
            .push_back(Ok(HttpResponse::new(status, body)));
        self
    }

    pub fn fail(self, reason: &str) -> Self {
        self.responses
            .lock()
            .unwrap()
            .push_back(Err(reason.to_owned()));
        self
    }

    pub fn sent(&self) -> Vec<(String, Value)> {
        self.sent.lock().unwrap().clone()
    }
}

impl Transport for FakeTransport {
    fn post_json(
        &self,
        url: &str,
        body: &Value,
    ) -> impl Future<Output = Result<HttpResponse, TransportError>> + Send {
        self.sent
            .lock()
            .unwrap()
            .push((url.to_owned(), body.clone()));
        let next = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("the test queued a response for every request");

        std::future::ready(next.map_err(Into::into))
    }
}

pub fn vectors() -> Value {
    serde_json::from_str(include_str!("../fixtures/php-vectors.json")).unwrap()
}

pub fn credentials(vectors: &Value, name: &str) -> moamalat_pay::Config {
    let credentials = &vectors["credentials"][name];
    moamalat_pay::Config::new(
        credentials["merchant_id"].as_str().unwrap(),
        credentials["terminal_id"].as_str().unwrap(),
        credentials["key"].as_str().unwrap(),
    )
    .with_notification_key(credentials["notification_key"].as_str())
}
