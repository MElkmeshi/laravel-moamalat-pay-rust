use serde_json::{Map, Value};

use crate::hash::{decode_notification_key, notification_message, verify_uppercase};
use crate::php::{loosely_equals_number, scalar_string};
use crate::{Config, Error};

/// The fields the PHP package stores from a notification, in its column order.
pub const FIELDS: [&str; 14] = [
    "MerchantId",
    "TerminalId",
    "DateTimeLocalTrxn",
    "TxnType",
    "Message",
    "PaidThrough",
    "SystemReference",
    "NetworkReference",
    "MerchantReference",
    "Amount",
    "Currency",
    "PayerAccount",
    "PayerName",
    "ActionCode",
];

/// The kind of transaction a notification reports, from its `TxnType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransactionType {
    /// `TxnType` 1.
    Sale,
    /// `TxnType` 2.
    Refund,
    /// `TxnType` 3.
    VoidSale,
    /// `TxnType` 4.
    VoidRefund,
}

impl TransactionType {
    /// The `TxnType` code.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Sale => 1,
            Self::Refund => 2,
            Self::VoidSale => 3,
            Self::VoidRefund => 4,
        }
    }
}

/// A notification Moamalat posts to the webhook after a transaction.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Notification {
    fields: Map<String, Value>,
}

impl Notification {
    /// A notification from its decoded JSON (or form) fields.
    #[must_use]
    pub fn from_map(fields: Map<String, Value>) -> Self {
        Self { fields }
    }

    /// A notification from a JSON body.
    pub fn from_json(body: &str) -> Result<Self, Error> {
        match serde_json::from_str(body) {
            Ok(Value::Object(fields)) => Ok(Self::from_map(fields)),
            Ok(_) => Err(Error::InvalidResponse(
                "a notification must be a JSON object".to_owned(),
            )),
            Err(error) => Err(Error::InvalidResponse(error.to_string())),
        }
    }

    /// A notification from form fields, all of which arrive as text.
    pub fn from_pairs<K: Into<String>, V: Into<String>>(
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        Self::from_map(
            pairs
                .into_iter()
                .map(|(key, value)| (key.into(), Value::String(value.into())))
                .collect(),
        )
    }

    /// Every field as received.
    #[must_use]
    pub fn fields(&self) -> &Map<String, Value> {
        &self.fields
    }

    /// One field as received.
    #[must_use]
    pub fn get(&self, field: &str) -> Option<&Value> {
        self.fields.get(field)
    }

    /// One field as text, the way PHP would store it in a string column: `None` when it is
    /// missing or `null`, and arrays or objects as JSON.
    #[must_use]
    pub fn text(&self, field: &str) -> Option<String> {
        match self.fields.get(field) {
            None | Some(Value::Null) => None,
            Some(value @ (Value::Array(_) | Value::Object(_))) => Some(value.to_string()),
            value => scalar_string(value),
        }
    }

    /// The `SecureHash` Moamalat sent.
    #[must_use]
    pub fn secure_hash(&self) -> Option<String> {
        self.text("SecureHash")
    }

    /// The transaction type, compared loosely as PHP's `switch` does.
    #[must_use]
    pub fn transaction_type(&self) -> Option<TransactionType> {
        let code = self.fields.get("TxnType");
        [
            TransactionType::Sale,
            TransactionType::Refund,
            TransactionType::VoidSale,
            TransactionType::VoidRefund,
        ]
        .into_iter()
        .find(|kind| loosely_equals_number(code, f64::from(kind.code())))
    }

    /// Whether Moamalat approved the transaction: `ActionCode` is the string `"00"`.
    #[must_use]
    pub fn is_approved(&self) -> bool {
        self.fields.get("ActionCode").and_then(Value::as_str) == Some("00")
    }

    /// Whether the `SecureHash` was made with the configured notification key.
    #[must_use]
    pub fn verify(&self, config: &Config) -> bool {
        config
            .notification_key()
            .is_some_and(|key| self.verify_with_key(key))
    }

    /// Whether the `SecureHash` was made with the hexadecimal notification key `key`.
    ///
    /// This matches the PHP package's `validateSecureHas` for every key except an empty one, which
    /// PHP accepts and this method rejects, because anyone can sign with an empty key.
    #[must_use]
    pub fn verify_with_key(&self, key: &str) -> bool {
        let Some(key) = decode_notification_key(key).filter(|key| !key.is_empty()) else {
            return false;
        };
        let field = |name: &str| scalar_string(self.fields.get(name));
        let (
            Some(amount),
            Some(currency),
            Some(date_time),
            Some(merchant_id),
            Some(terminal_id),
            Some(provided),
        ) = (
            field("Amount"),
            field("Currency"),
            field("DateTimeLocalTrxn"),
            field("MerchantId"),
            field("TerminalId"),
            field("SecureHash"),
        )
        else {
            return false;
        };
        let message =
            notification_message(&amount, &currency, &date_time, &merchant_id, &terminal_id);

        verify_uppercase(&key, &message, &provided)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn notification(value: Value) -> Notification {
        match value {
            Value::Object(fields) => Notification::from_map(fields),
            _ => unreachable!(),
        }
    }

    #[test]
    fn transaction_types_compare_loosely() {
        assert_eq!(
            notification(json!({"TxnType": 1})).transaction_type(),
            Some(TransactionType::Sale)
        );
        assert_eq!(
            notification(json!({"TxnType": "2"})).transaction_type(),
            Some(TransactionType::Refund)
        );
        assert_eq!(
            notification(json!({"TxnType": "3"})).transaction_type(),
            Some(TransactionType::VoidSale)
        );
        assert_eq!(
            notification(json!({"TxnType": 4.0})).transaction_type(),
            Some(TransactionType::VoidRefund)
        );
        assert_eq!(notification(json!({"TxnType": 5})).transaction_type(), None);
        assert_eq!(notification(json!({})).transaction_type(), None);
    }

    #[test]
    fn approval_needs_the_string_action_code() {
        assert!(notification(json!({"ActionCode": "00"})).is_approved());
        assert!(!notification(json!({"ActionCode": 0})).is_approved());
        assert!(!notification(json!({"ActionCode": "05"})).is_approved());
    }

    #[test]
    fn text_matches_what_php_stores() {
        let notification =
            notification(json!({"Amount": 12.5, "TxnType": 1, "Message": null, "Extra": ["a"]}));

        assert_eq!(notification.text("Amount").as_deref(), Some("12.5"));
        assert_eq!(notification.text("TxnType").as_deref(), Some("1"));
        assert_eq!(notification.text("Message"), None);
        assert_eq!(notification.text("Missing"), None);
        assert_eq!(notification.text("Extra").as_deref(), Some("[\"a\"]"));
    }

    #[test]
    fn form_notifications_and_json_notifications_are_equivalent() {
        let form = Notification::from_pairs([("Amount", "1000"), ("ActionCode", "00")]);
        let json = Notification::from_json(r#"{"Amount":"1000","ActionCode":"00"}"#).unwrap();

        assert_eq!(form, json);
        assert!(Notification::from_json("[]").is_err());
        assert!(Notification::from_json("nope").is_err());
    }

    #[test]
    fn nothing_verifies_without_a_notification_key() {
        let notification = notification(json!({"SecureHash": "00"}));

        assert!(!notification.verify(&Config::new("1", "2", "aa")));
        assert!(!notification.verify_with_key(""));
        assert!(!notification.verify_with_key("not hex"));
    }
}
