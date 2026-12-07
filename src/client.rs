use std::fmt;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::hash::{api_message, sign};
use crate::php::{loosely_equals_number, scalar_string};
use crate::{Checkout, Config, Error, Notification, Refund, SecureKey, Transaction, Transport};

type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// The Moamalat client: signs Lightbox payments and calls the transaction and refund APIs.
#[derive(Clone)]
pub struct MoamalatPay<T> {
    config: Config,
    transport: T,
    clock: Clock,
}

impl<T> fmt::Debug for MoamalatPay<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MoamalatPay")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl<T: Transport> MoamalatPay<T> {
    /// A client for `config` that sends requests through `transport`.
    pub fn new(config: Config, transport: T) -> Self {
        Self {
            config,
            transport,
            clock: Arc::new(unix_time),
        }
    }

    /// Read `DateTimeLocalTrxn` from `clock` instead of the system clock.
    #[must_use]
    pub fn with_clock(mut self, clock: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The transport.
    #[must_use]
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// The current `DateTimeLocalTrxn`, in Unix seconds.
    #[must_use]
    pub fn now(&self) -> u64 {
        (self.clock)()
    }

    /// Sign a Lightbox payment of `amount` dirhams now, as the secure hash endpoint does.
    pub fn secure_key(&self, amount: u64, merchant_reference: &str) -> Result<SecureKey, Error> {
        SecureKey::generate(&self.config, amount, merchant_reference, self.now())
    }

    /// A signed Lightbox checkout of `amount` dirhams, for pages that sign on the server.
    pub fn checkout(
        &self,
        amount: u64,
        merchant_reference: impl Into<String>,
    ) -> Result<Checkout, Error> {
        Checkout::new(&self.config, amount, merchant_reference, self.now())
    }

    /// Whether `notification` carries a valid `SecureHash`.
    #[must_use]
    pub fn verify_notification(&self, notification: &Notification) -> bool {
        notification.verify(&self.config)
    }

    /// Look up the single transaction matching both references, as the PHP package's
    /// `new Transaction($networkReference, $merchantReference)` does. Pass an empty string to
    /// match on one reference only.
    pub async fn transaction(
        &self,
        network_reference: &str,
        merchant_reference: &str,
    ) -> Result<Transaction, Error> {
        let mut body = self.signed_body()?;
        body.insert("NetworkReference".to_owned(), json!(network_reference));
        body.insert("MerchantReference".to_owned(), json!(merchant_reference));
        body.insert("DisplayLength".to_owned(), json!(1));
        body.insert("DisplayStart".to_owned(), json!(0));

        let url = self.config.environment().filter_transactions_url();
        let response = self.send(&url, body).await?;
        if !loosely_equals_number(response.get("TotalCountAllTransaction"), 1.0) {
            return Err(Error::NotFound(message(&response)));
        }
        let data = response
            .get("Transactions")
            .and_then(|transactions| transactions.get(0))
            .and_then(|day| day.get("DateTransactions"))
            .and_then(|transactions| transactions.get(0))
            .and_then(Value::as_object)
            .cloned()
            .ok_or_else(|| Error::InvalidResponse("the transaction list is empty".to_owned()))?;

        Ok(Transaction::new(data, response))
    }

    /// Refund `amount` dirhams of the transaction with this system reference.
    pub async fn refund_by_system_reference(
        &self,
        system_reference: &str,
        amount: u64,
    ) -> Result<Refund, Error> {
        self.refund("SystemReference", system_reference, amount)
            .await
    }

    /// Refund `amount` dirhams of the transaction with this network reference.
    pub async fn refund_by_network_reference(
        &self,
        network_reference: &str,
        amount: u64,
    ) -> Result<Refund, Error> {
        self.refund("NetworkReference", network_reference, amount)
            .await
    }

    async fn refund(
        &self,
        reference_field: &str,
        reference: &str,
        amount: u64,
    ) -> Result<Refund, Error> {
        let mut body = self.signed_body()?;
        body.insert(reference_field.to_owned(), json!(reference));
        body.insert("AmountTrxn".to_owned(), json!(amount));

        let url = self.config.environment().refund_transaction_url();
        let response = self.send(&url, body).await?;
        if response.get("Success") != Some(&Value::Bool(true)) {
            return Err(Error::Declined(message(&response)));
        }

        Ok(Refund::new(response))
    }

    fn signed_body(&self) -> Result<Map<String, Value>, Error> {
        let (merchant_id, terminal_id, key) = self.config.credentials()?;
        let now = self.now();
        let mut body = Map::new();
        body.insert("TerminalId".to_owned(), json!(terminal_id));
        body.insert("MerchantId".to_owned(), json!(merchant_id));
        body.insert("DateTimeLocalTrxn".to_owned(), json!(now));
        body.insert(
            "SecureHash".to_owned(),
            json!(sign(&key, &api_message(now, merchant_id, terminal_id))),
        );

        Ok(body)
    }

    async fn send(&self, url: &str, body: Map<String, Value>) -> Result<Map<String, Value>, Error> {
        let response = self
            .transport
            .post_json(url, &Value::Object(body))
            .await
            .map_err(Error::Transport)?;
        let parsed = serde_json::from_str::<Value>(response.body()).ok();
        let object = match parsed {
            Some(Value::Object(object)) => Some(object),
            _ => None,
        };
        if response.status() != 200 {
            return Err(Error::Gateway(
                response.status(),
                object.as_ref().and_then(message),
            ));
        }

        object.ok_or_else(|| Error::InvalidResponse("the body is not a JSON object".to_owned()))
    }
}

fn message(response: &Map<String, Value>) -> Option<String> {
    match response.get("Message") {
        None | Some(Value::Null) => None,
        value => scalar_string(value),
    }
}

fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
