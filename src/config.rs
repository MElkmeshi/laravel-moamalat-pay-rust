use std::fmt;

use crate::Error;
use crate::hash;
use crate::php::truthy;

/// Which Moamalat gateway the package talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Environment {
    /// `tnpg.moamalat.net`, Moamalat's test gateway. This is the default, as in the PHP package.
    #[default]
    Testing,
    /// `npg.moamalat.net`, the live gateway.
    Production,
}

impl Environment {
    /// The gateway's host name.
    #[must_use]
    pub const fn host(self) -> &'static str {
        match self {
            Self::Testing => "tnpg.moamalat.net",
            Self::Production => "npg.moamalat.net",
        }
    }

    /// The `FilterTransactions` endpoint used to look a transaction up.
    #[must_use]
    pub fn filter_transactions_url(self) -> String {
        format!(
            "https://{}/cube/paylink.svc/api/FilterTransactions",
            self.host()
        )
    }

    /// The `RefundTransaction` endpoint.
    #[must_use]
    pub fn refund_transaction_url(self) -> String {
        format!(
            "https://{}/cube/paylink.svc/api/RefundTransaction",
            self.host()
        )
    }

    /// The Lightbox script that checkout pages load.
    #[must_use]
    pub fn lightbox_script_url(self) -> String {
        format!("https://{}:6006/js/lightbox.js", self.host())
    }
}

/// The `moamalat-pay` configuration: credentials, gateway environment, Lightbox options and the
/// notification (webhook) settings.
#[derive(Clone, PartialEq, Eq)]
#[must_use]
pub struct Config {
    merchant_id: String,
    terminal_id: String,
    key: String,
    environment: Environment,
    show_logs: bool,
    enable_cancel_event_on_success: bool,
    secure_key_url: String,
    notification_key: Option<String>,
    notification_url: String,
    notification_table: String,
    allowed_ips: Vec<String>,
}

impl Config {
    /// The merchant ID (MID, or outlet number).
    pub const ENV_MERCHANT_ID: &'static str = "MOAMALATPAY_MID";
    /// The terminal ID (TID).
    pub const ENV_TERMINAL_ID: &'static str = "MOAMALATPAY_TID";
    /// The hexadecimal secure key that signs Lightbox and API requests.
    pub const ENV_KEY: &'static str = "MOAMALATPAY_KEY";
    /// Any value PHP treats as true selects the production gateway.
    pub const ENV_PRODUCTION: &'static str = "MOAMALATPAY_PRODUCTION";
    /// The hexadecimal key that signs notifications Moamalat sends to the webhook.
    pub const ENV_NOTIFICATION_KEY: &'static str = "MOAMALATPAY_NOTIFICATION_KEY";

    /// Credentials for the testing gateway, with the PHP package's defaults for everything else.
    pub fn new(
        merchant_id: impl Into<String>,
        terminal_id: impl Into<String>,
        key: impl Into<String>,
    ) -> Self {
        Self {
            merchant_id: merchant_id.into(),
            terminal_id: terminal_id.into(),
            key: key.into(),
            environment: Environment::Testing,
            show_logs: false,
            enable_cancel_event_on_success: true,
            secure_key_url: "moamalat-pay/securekey".to_owned(),
            notification_key: None,
            notification_url: "moamalat-pay/notify".to_owned(),
            notification_table: "moamalat_pay_notifications".to_owned(),
            allowed_ips: vec!["*".to_owned()],
        }
    }

    /// Read the PHP package's environment variables from the process environment.
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Read the PHP package's environment variables through `lookup`, interpreting values the way
    /// Laravel's `env()` and PHP's truthiness do, so one `.env` file configures both apps alike.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let read = |name: &str| lookup(name).and_then(|value| laravel_env(&value));
        let production = read(Self::ENV_PRODUCTION).is_some_and(|value| truthy(&value));

        Self::new(
            read(Self::ENV_MERCHANT_ID).unwrap_or_default(),
            read(Self::ENV_TERMINAL_ID).unwrap_or_default(),
            read(Self::ENV_KEY).unwrap_or_default(),
        )
        .with_production(production)
        .with_notification_key(read(Self::ENV_NOTIFICATION_KEY).filter(|key| !key.is_empty()))
    }

    /// Select the gateway.
    pub fn with_environment(mut self, environment: Environment) -> Self {
        self.environment = environment;
        self
    }

    /// Select the production gateway when `production` is true, the testing gateway otherwise.
    pub fn with_production(self, production: bool) -> Self {
        self.with_environment(if production {
            Environment::Production
        } else {
            Environment::Testing
        })
    }

    /// Set or clear the notification key. Without one, no notification verifies.
    pub fn with_notification_key<K: Into<String>>(mut self, key: Option<K>) -> Self {
        self.notification_key = key.map(Into::into);
        self
    }

    /// Log Lightbox configuration and responses in the browser console.
    pub fn with_show_logs(mut self, show_logs: bool) -> Self {
        self.show_logs = show_logs;
        self
    }

    /// Fire `moamalatCancel` even after a payment completed, as the PHP package does by default.
    pub fn with_cancel_event_on_success(mut self, enabled: bool) -> Self {
        self.enable_cancel_event_on_success = enabled;
        self
    }

    /// The path of the secure hash endpoint, under the API prefix.
    pub fn with_secure_key_url(mut self, url: impl Into<String>) -> Self {
        self.secure_key_url = url.into();
        self
    }

    /// The path of the notification webhook, under the API prefix.
    pub fn with_notification_url(mut self, url: impl Into<String>) -> Self {
        self.notification_url = url.into();
        self
    }

    /// The table that stores notifications.
    pub fn with_notification_table(mut self, table: impl Into<String>) -> Self {
        self.notification_table = table.into();
        self
    }

    /// The addresses allowed to post notifications. `*` allows every address.
    pub fn with_allowed_ips<I: Into<String>>(mut self, ips: impl IntoIterator<Item = I>) -> Self {
        self.allowed_ips = ips.into_iter().map(Into::into).collect();
        self
    }

    /// The merchant ID (MID).
    #[must_use]
    pub fn merchant_id(&self) -> &str {
        &self.merchant_id
    }

    /// The terminal ID (TID).
    #[must_use]
    pub fn terminal_id(&self) -> &str {
        &self.terminal_id
    }

    /// The hexadecimal secure key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The selected gateway.
    #[must_use]
    pub fn environment(&self) -> Environment {
        self.environment
    }

    /// Whether requests go to the production gateway.
    #[must_use]
    pub fn is_production(&self) -> bool {
        self.environment == Environment::Production
    }

    /// Whether the Lightbox script logs to the browser console.
    #[must_use]
    pub fn show_logs(&self) -> bool {
        self.show_logs
    }

    /// Whether `moamalatCancel` fires after a completed payment.
    #[must_use]
    pub fn enable_cancel_event_on_success(&self) -> bool {
        self.enable_cancel_event_on_success
    }

    /// The secure hash endpoint's path under the API prefix.
    #[must_use]
    pub fn secure_key_url(&self) -> &str {
        &self.secure_key_url
    }

    /// The hexadecimal notification key, when one is set.
    #[must_use]
    pub fn notification_key(&self) -> Option<&str> {
        self.notification_key.as_deref()
    }

    /// The webhook's path under the API prefix.
    #[must_use]
    pub fn notification_url(&self) -> &str {
        &self.notification_url
    }

    /// The table that stores notifications.
    #[must_use]
    pub fn notification_table(&self) -> &str {
        &self.notification_table
    }

    /// The addresses allowed to post notifications.
    #[must_use]
    pub fn allowed_ips(&self) -> &[String] {
        &self.allowed_ips
    }

    /// Whether `ip` may post notifications.
    #[must_use]
    pub fn allows_ip(&self, ip: &str) -> bool {
        self.allowed_ips
            .iter()
            .any(|allowed| allowed == "*" || allowed == ip)
    }

    pub(crate) fn credentials(&self) -> Result<(&str, &str, Vec<u8>), Error> {
        if self.merchant_id.is_empty() {
            return Err(Error::MissingCredential(Self::ENV_MERCHANT_ID));
        }
        if self.terminal_id.is_empty() {
            return Err(Error::MissingCredential(Self::ENV_TERMINAL_ID));
        }
        if self.key.is_empty() {
            return Err(Error::MissingCredential(Self::ENV_KEY));
        }

        Ok((
            &self.merchant_id,
            &self.terminal_id,
            hash::decode_key(&self.key)?,
        ))
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted = |value: bool| if value { "[redacted]" } else { "[empty]" };
        formatter
            .debug_struct("Config")
            .field("merchant_id", &self.merchant_id)
            .field("terminal_id", &self.terminal_id)
            .field("key", &redacted(!self.key.is_empty()))
            .field("environment", &self.environment)
            .field("show_logs", &self.show_logs)
            .field(
                "enable_cancel_event_on_success",
                &self.enable_cancel_event_on_success,
            )
            .field("secure_key_url", &self.secure_key_url)
            .field(
                "notification_key",
                &redacted(self.notification_key.is_some()),
            )
            .field("notification_url", &self.notification_url)
            .field("notification_table", &self.notification_table)
            .field("allowed_ips", &self.allowed_ips)
            .finish()
    }
}

fn laravel_env(raw: &str) -> Option<String> {
    let value = ['"', '\'']
        .into_iter()
        .find_map(|quote| raw.strip_prefix(quote)?.strip_suffix(quote))
        .filter(|_| raw.len() >= 2)
        .unwrap_or(raw);

    match value.to_ascii_lowercase().as_str() {
        "null" | "(null)" => None,
        "empty" | "(empty)" | "false" | "(false)" => Some(String::new()),
        "true" | "(true)" => Some("1".to_owned()),
        _ => Some(value.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(pairs: &[(&str, &str)]) -> Config {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(move |name| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        })
    }

    #[test]
    fn reads_the_php_package_environment_variables() {
        let config = lookup(&[
            ("MOAMALATPAY_MID", "10004188779"),
            ("MOAMALATPAY_TID", "49077229"),
            ("MOAMALATPAY_KEY", "\"3132\""),
            ("MOAMALATPAY_NOTIFICATION_KEY", "abcd"),
            ("MOAMALATPAY_PRODUCTION", "true"),
        ]);

        assert_eq!(config.merchant_id(), "10004188779");
        assert_eq!(config.terminal_id(), "49077229");
        assert_eq!(config.key(), "3132");
        assert_eq!(config.notification_key(), Some("abcd"));
        assert!(config.is_production());
    }

    #[test]
    fn production_follows_php_truthiness() {
        for (value, production) in [
            ("true", true),
            ("(true)", true),
            ("1", true),
            ("yes", true),
            ("off", true),
            ("false", false),
            ("(false)", false),
            ("0", false),
            ("", false),
            ("null", false),
            ("empty", false),
        ] {
            assert_eq!(
                lookup(&[("MOAMALATPAY_PRODUCTION", value)]).is_production(),
                production,
                "{value}"
            );
        }
        assert!(!lookup(&[]).is_production());
    }

    #[test]
    fn defaults_match_the_php_config_file() {
        let config = Config::new("1", "2", "aa");

        assert_eq!(config.environment(), Environment::Testing);
        assert!(!config.show_logs());
        assert!(config.enable_cancel_event_on_success());
        assert_eq!(config.secure_key_url(), "moamalat-pay/securekey");
        assert_eq!(config.notification_url(), "moamalat-pay/notify");
        assert_eq!(config.notification_table(), "moamalat_pay_notifications");
        assert_eq!(config.allowed_ips(), ["*"]);
        assert_eq!(config.notification_key(), None);
    }

    #[test]
    fn allowed_ips_accept_a_wildcard_or_exact_addresses() {
        let config = Config::new("1", "2", "aa");
        assert!(config.allows_ip("203.0.113.9"));

        let config = config.with_allowed_ips(["10.0.0.1"]);
        assert!(config.allows_ip("10.0.0.1"));
        assert!(!config.allows_ip("10.0.0.2"));
    }

    #[test]
    fn missing_credentials_name_their_variable() {
        assert!(matches!(
            Config::new("", "2", "aa").credentials(),
            Err(Error::MissingCredential("MOAMALATPAY_MID"))
        ));
        assert!(matches!(
            Config::new("1", "", "aa").credentials(),
            Err(Error::MissingCredential("MOAMALATPAY_TID"))
        ));
        assert!(matches!(
            Config::new("1", "2", "").credentials(),
            Err(Error::MissingCredential("MOAMALATPAY_KEY"))
        ));
        assert!(matches!(
            Config::new("1", "2", "xyz").credentials(),
            Err(Error::InvalidKey)
        ));
    }

    #[test]
    fn debug_output_hides_the_keys() {
        let debug = format!(
            "{:?}",
            Config::new("1", "2", "deadbeef").with_notification_key(Some("cafe"))
        );

        assert!(!debug.contains("deadbeef"));
        assert!(!debug.contains("cafe"));
    }

    #[test]
    fn urls_follow_the_environment() {
        assert_eq!(
            Environment::Testing.filter_transactions_url(),
            "https://tnpg.moamalat.net/cube/paylink.svc/api/FilterTransactions"
        );
        assert_eq!(
            Environment::Production.refund_transaction_url(),
            "https://npg.moamalat.net/cube/paylink.svc/api/RefundTransaction"
        );
        assert_eq!(
            Environment::Production.lightbox_script_url(),
            "https://npg.moamalat.net:6006/js/lightbox.js"
        );
    }
}
