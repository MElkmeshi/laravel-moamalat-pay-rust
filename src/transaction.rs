use serde_json::{Map, Value};

use crate::php::{loosely_equals_number, scalar_string};

/// A transaction found by [`MoamalatPay::transaction`](crate::MoamalatPay::transaction): the first
/// entry of `Transactions[0].DateTransactions`, plus the whole response.
#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    data: Map<String, Value>,
    response: Map<String, Value>,
}

impl Transaction {
    pub(crate) fn new(data: Map<String, Value>, response: Map<String, Value>) -> Self {
        Self { data, response }
    }

    /// Every property of the transaction, as Moamalat sent it.
    #[must_use]
    pub fn all(&self) -> &Map<String, Value> {
        &self.data
    }

    /// One property, such as `CardNo` or `AmountTrxn`.
    #[must_use]
    pub fn get(&self, property: &str) -> Option<&Value> {
        self.data.get(property)
    }

    /// One property as text, the way PHP would print it. `None` when it is missing, `null` or
    /// not a scalar.
    #[must_use]
    pub fn text(&self, property: &str) -> Option<String> {
        match self.data.get(property) {
            None | Some(Value::Null) => None,
            value => scalar_string(value),
        }
    }

    /// The whole `FilterTransactions` response.
    #[must_use]
    pub fn response(&self) -> &Map<String, Value> {
        &self.response
    }

    /// The transaction status, such as `Approved`.
    #[must_use]
    pub fn status(&self) -> Option<&str> {
        self.data.get("Status").and_then(Value::as_str)
    }

    /// The masked card number.
    #[must_use]
    pub fn card_number(&self) -> Option<&str> {
        self.data
            .get("CardNo")
            .and_then(Value::as_str)
            .filter(|card| !card.is_empty())
    }

    /// The network reference (RRN).
    #[must_use]
    pub fn network_reference(&self) -> Option<String> {
        self.text("RRN")
    }

    /// The approved amount in dirhams, when `AmountTrxn` is a whole number.
    #[must_use]
    pub fn amount(&self) -> Option<u64> {
        match self.data.get("AmountTrxn")? {
            Value::Number(number) => number.as_u64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    /// The PHP package's `checkApproved`: the status is `Approved` and, when given, the amount
    /// (compared numerically) and the card number match.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn check_approved(&self, amount: Option<u64>, card: Option<&str>) -> bool {
        let amount_matches = amount
            .is_none_or(|amount| loosely_equals_number(self.data.get("AmountTrxn"), amount as f64));
        let card_matches = card.is_none_or(|card| self.card_number() == Some(card));

        amount_matches && card_matches && self.status() == Some("Approved")
    }

    /// Whether the status is `Approved`.
    #[must_use]
    pub fn is_approved(&self) -> bool {
        self.check_approved(None, None)
    }
}
