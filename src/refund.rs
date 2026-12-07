use serde_json::{Map, Value};

use crate::php::scalar_string;

/// The response to a successful `RefundTransaction` request.
#[derive(Debug, Clone, PartialEq)]
pub struct Refund {
    response: Map<String, Value>,
}

impl Refund {
    pub(crate) fn new(response: Map<String, Value>) -> Self {
        Self { response }
    }

    /// Every property of the response.
    #[must_use]
    pub fn all(&self) -> &Map<String, Value> {
        &self.response
    }

    /// One property of the response.
    #[must_use]
    pub fn get(&self, property: &str) -> Option<&Value> {
        self.response.get(property)
    }

    /// The system reference of the new refund transaction (`RefNumber`).
    #[must_use]
    pub fn ref_number(&self) -> Option<String> {
        match self.response.get("RefNumber") {
            None | Some(Value::Null) => None,
            value => scalar_string(value),
        }
    }
}
