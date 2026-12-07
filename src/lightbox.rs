//! The Lightbox checkout: secure hashes for the browser and the script that opens the Lightbox.

use serde::Serialize;

use crate::hash::{checkout_message, sign};
use crate::{Config, Error};

const INIT_SCRIPT: &str = include_str!("lightbox.js");

/// What the secure hash endpoint returns: `{"secureHash": "...", "DateTimeLocalTrxn": 1700000000}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SecureKey {
    #[serde(rename = "secureHash")]
    secure_hash: String,
    #[serde(rename = "DateTimeLocalTrxn")]
    date_time_local_trxn: u64,
}

impl SecureKey {
    /// Sign a Lightbox payment of `amount` dirhams for `merchant_reference` at the Unix time
    /// `date_time_local_trxn`.
    pub fn generate(
        config: &Config,
        amount: u64,
        merchant_reference: &str,
        date_time_local_trxn: u64,
    ) -> Result<Self, Error> {
        let (merchant_id, terminal_id, key) = config.credentials()?;
        let message = checkout_message(
            amount,
            date_time_local_trxn,
            merchant_id,
            merchant_reference,
            terminal_id,
        );

        Ok(Self {
            secure_hash: sign(&key, &message),
            date_time_local_trxn,
        })
    }

    /// The lowercase hexadecimal hash.
    #[must_use]
    pub fn secure_hash(&self) -> &str {
        &self.secure_hash
    }

    /// The signed Unix time, which the Lightbox expects as `TrxDateTime`.
    #[must_use]
    pub fn date_time_local_trxn(&self) -> u64 {
        self.date_time_local_trxn
    }
}

/// A complete, signed `Lightbox.Checkout.configure` payload, for pages that sign on the server
/// instead of fetching the secure hash endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Checkout {
    #[serde(rename = "MID")]
    mid: String,
    #[serde(rename = "TID")]
    tid: String,
    amount_trxn: u64,
    merchant_reference: String,
    trx_date_time: u64,
    secure_hash: String,
}

impl Checkout {
    /// Sign a checkout of `amount` dirhams for `merchant_reference` at `date_time_local_trxn`.
    pub fn new(
        config: &Config,
        amount: u64,
        merchant_reference: impl Into<String>,
        date_time_local_trxn: u64,
    ) -> Result<Self, Error> {
        let merchant_reference = merchant_reference.into();
        let key = SecureKey::generate(config, amount, &merchant_reference, date_time_local_trxn)?;

        Ok(Self {
            mid: config.merchant_id().to_owned(),
            tid: config.terminal_id().to_owned(),
            amount_trxn: amount,
            merchant_reference,
            trx_date_time: key.date_time_local_trxn,
            secure_hash: key.secure_hash,
        })
    }

    /// The amount in dirhams.
    #[must_use]
    pub fn amount(&self) -> u64 {
        self.amount_trxn
    }

    /// The merchant reference.
    #[must_use]
    pub fn merchant_reference(&self) -> &str {
        &self.merchant_reference
    }

    /// The secure hash.
    #[must_use]
    pub fn secure_hash(&self) -> &str {
        &self.secure_hash
    }

    /// The signed Unix time.
    #[must_use]
    pub fn trx_date_time(&self) -> u64 {
        self.trx_date_time
    }

    /// The payload as JSON, safe to embed in a `<script>` element.
    #[must_use]
    pub fn to_json(&self) -> String {
        script_json(&serde_json::json!({
            "MID": self.mid,
            "TID": self.tid,
            "AmountTrxn": self.amount_trxn,
            "MerchantReference": self.merchant_reference,
            "TrxDateTime": self.trx_date_time,
            "SecureHash": self.secure_hash,
        }))
    }

    /// The HTML that loads the Lightbox and opens it with this payload. It fires the same
    /// `moamalatCompleted`, `moamalatError` and `moamalatCancel` window events as the PHP
    /// component.
    #[must_use]
    pub fn to_html(&self, config: &Config) -> String {
        format!(
            "{}\n<script>\n{}</script>\n<script>window.MoamalatPayCheckout({}, {}, {});</script>",
            script_tag(config),
            INIT_SCRIPT,
            self.to_json(),
            config.enable_cancel_event_on_success(),
            config.show_logs(),
        )
    }
}

/// The `<script>` element that loads Moamalat's Lightbox.
#[must_use]
pub fn script_tag(config: &Config) -> String {
    format!(
        "<script src=\"{}\"></script>",
        config.environment().lightbox_script_url()
    )
}

/// The PHP package's `MoamalatPay::init()`: the Lightbox script and a global `_moamalatPay` whose
/// `pay(amount, reference)` fetches a secure hash from `secure_key_url` and opens the Lightbox.
/// Render it once per page.
#[must_use]
pub fn init_script(config: &Config, secure_key_url: &str) -> String {
    let settings = serde_json::json!({
        "merchantId": config.merchant_id(),
        "terminalId": config.terminal_id(),
        "secureKeyUrl": secure_key_url,
        "enableCancelEventOnSuccess": config.enable_cancel_event_on_success(),
        "debug": config.show_logs(),
        "mode": if config.is_production() { "production" } else { "test" },
    });

    format!(
        "{}\n<script>\n{}</script>\n<script>window.MoamalatPayInit({});</script>",
        script_tag(config),
        INIT_SCRIPT,
        script_json(&settings),
    )
}

/// The PHP package's `MoamalatPay::pay($amount, $reference)`: a `<script>` element that starts a
/// payment through the object [`init_script`] created.
#[must_use]
pub fn pay_script(amount: u64, merchant_reference: &str) -> String {
    format!(
        "<script> _moamalatPay.pay({amount}, {}); </script>",
        script_json(&serde_json::Value::String(merchant_reference.to_owned()))
    )
}

fn script_json(value: &serde_json::Value) -> String {
    value
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::new("10004188779", "49077229", "3132")
    }

    #[test]
    fn checkout_serializes_with_the_lightbox_field_names() {
        let checkout = Checkout::new(&config(), 1000, "ref", 1_700_000_000).unwrap();
        let json: serde_json::Value = serde_json::from_str(&checkout.to_json()).unwrap();

        assert_eq!(json["MID"], "10004188779");
        assert_eq!(json["TID"], "49077229");
        assert_eq!(json["AmountTrxn"], 1000);
        assert_eq!(json["MerchantReference"], "ref");
        assert_eq!(json["TrxDateTime"], 1_700_000_000);
        assert_eq!(json["SecureHash"], checkout.secure_hash());
    }

    #[test]
    fn secure_key_serializes_like_the_php_endpoint() {
        let key = SecureKey::generate(&config(), 1000, "", 1_700_000_000).unwrap();
        let json = serde_json::to_value(&key).unwrap();

        assert_eq!(json["DateTimeLocalTrxn"], 1_700_000_000);
        assert_eq!(json["secureHash"], key.secure_hash());
    }

    #[test]
    fn scripts_cannot_be_broken_out_of() {
        let checkout =
            Checkout::new(&config(), 5, "</script><script>alert(1)</script>", 1).unwrap();

        let html = checkout.to_html(&config());

        assert!(!html.contains("</script><script>alert"));
        assert!(html.contains("window.MoamalatPayCheckout({"));
        assert!(html.contains("tnpg.moamalat.net:6006/js/lightbox.js"));
        assert!(!pay_script(5, "</script>").contains("</script>\""));
        assert_eq!(
            pay_script(5, "a'b"),
            "<script> _moamalatPay.pay(5, \"a'b\"); </script>"
        );
    }

    #[test]
    fn script_tag_follows_the_environment() {
        assert_eq!(
            script_tag(&config()),
            "<script src=\"https://tnpg.moamalat.net:6006/js/lightbox.js\"></script>"
        );
        assert!(
            script_tag(&config().with_production(true)).contains("https://npg.moamalat.net:6006/")
        );
    }

    #[test]
    fn init_script_defines_the_global_object() {
        let html = init_script(&config(), "https://shop.test/api/moamalat-pay/securekey");

        assert!(html.contains("window.MoamalatPayInit"));
        assert!(html.contains("\"secureKeyUrl\":\"https://shop.test/api/moamalat-pay/securekey\""));
        assert!(html.contains("\"merchantId\":\"10004188779\""));
    }
}
