# laravel-moamalat-pay

Moamalat (Libya) payment gateway for Rust: Lightbox secure hashes, transaction lookups, refunds and
notification (webhook) verification, ported from the PHP package
[`alifaraun/laravel-moamalat-pay`](https://github.com/alifaraun/laravel-moamalat-pay).

- A framework-independent core that works with any HTTP client.
- Every secure hash is byte-for-byte the one the PHP package computes, so a Rust service and a PHP
  app can share credentials, a `.env` file and the notifications table.
- An optional [Laravel for Rust](https://github.com/laravel/rust-framework) service provider with
  the PHP package's routes, events, migration and configuration keys.

## Installation

```toml
[dependencies]
laravel-moamalat-pay = "0.1"
```

The library is imported as `moamalat_pay`.

| Feature | Adds |
| --- | --- |
| *(none)* | The core: configuration, hashes, Lightbox HTML, the API client, notifications. |
| `laravel` | `MoamalatPayServiceProvider`, the routes, the events and `LaravelTransport`. Needs `laravel-rust >=0.2, <1`. |
| `database` | `laravel`, plus the notifications migration and storage. Your app picks the database driver. |

The minimum supported Rust version is 1.99 (edition 2024).

## Configuration

The package reads the PHP package's environment variables, with the same meaning:

| Variable | PHP config key | Purpose |
| --- | --- | --- |
| `MOAMALATPAY_MID` | `moamalat-pay.merchant_id` | Merchant ID (outlet number). |
| `MOAMALATPAY_TID` | `moamalat-pay.terminal_id` | Terminal ID. |
| `MOAMALATPAY_KEY` | `moamalat-pay.key` | Hexadecimal secure key that signs Lightbox and API requests. |
| `MOAMALATPAY_PRODUCTION` | `moamalat-pay.production` | Any value PHP treats as true selects `npg.moamalat.net`; otherwise `tnpg.moamalat.net` is used. |
| `MOAMALATPAY_NOTIFICATION_KEY` | `moamalat-pay.notification.key` | Hexadecimal key Moamalat signs notifications with. |

`MOAMALATPAY_PRODUCTION` follows Laravel's `env()` and PHP truthiness on purpose: `true`, `1` and any
other non-empty value except `0`, `false` and `empty` select production, exactly as in the PHP app.

The keys the PHP config file sets in code have builder methods with the same defaults:

| PHP config key | Default | `Config` method |
| --- | --- | --- |
| `show_logs` | `false` | `with_show_logs` |
| `enable_cancel_event_on_success` | `true` | `with_cancel_event_on_success` |
| `generate-securekey.url` | `moamalat-pay/securekey` | `with_secure_key_url` |
| `notification.url` | `moamalat-pay/notify` | `with_notification_url` |
| `notification.table` | `moamalat_pay_notifications` | `with_notification_table` |
| `notification.allowed_ips` | `["*"]` | `with_allowed_ips` |

```rust
use moamalat_pay::{Config, Environment};

let config = Config::from_env();

let config = Config::new("10004188779", "49077229", "3935...6965")
    .with_environment(Environment::Production)
    .with_notification_key(Some("3935...6965"))
    .with_allowed_ips(["203.0.113.10"]);
```

`Debug` output never shows either key.

## Lightbox checkout

Amounts are in dirhams (1 LYD = 1000 dirhams), as Moamalat expects.

Sign on the server and open the Lightbox directly:

```rust
use moamalat_pay::Checkout;

let checkout = Checkout::new(&config, 25_000, "order-42", unix_time)?;
let html = checkout.to_html(&config);
```

`to_html` loads `https://{t}npg.moamalat.net:6006/js/lightbox.js`, configures
`Lightbox.Checkout` and fires the PHP component's window events: `moamalatCompleted` (with the
Lightbox data as `detail`), `moamalatError` and `moamalatCancel`. `checkout.to_json()` gives the
`Lightbox.Checkout.configure` payload (`MID`, `TID`, `AmountTrxn`, `MerchantReference`,
`TrxDateTime`, `SecureHash`) for your own script.

Or use the PHP package's browser flow, where the page asks the secure hash endpoint for a hash:

```rust
use moamalat_pay::lightbox;

let head = lightbox::init_script(&config, "https://shop.test/api/moamalat-pay/securekey");
let button = lightbox::pay_script(25_000, "order-42");
```

These are `MoamalatPay::init()` and `MoamalatPay::pay($amount, $reference)`: a global
`_moamalatPay.pay(amount, reference)` fetches `?MID=&TID=&amount=&merchantReference=` and opens
the Lightbox. Every value is JSON-encoded and escaped for `<script>` elements.

`SecureKey::generate(&config, amount, reference, unix_time)` serializes to the endpoint's response,
`{"secureHash": "...", "DateTimeLocalTrxn": 1700000000}`.

## Transactions and refunds

`MoamalatPay` sends `FilterTransactions` and `RefundTransaction` requests through any
`Transport`. For example, with `reqwest`:

```rust
use moamalat_pay::{HttpResponse, MoamalatPay, Transport, TransportError};
use serde_json::Value;

struct Reqwest(reqwest::Client);

impl Transport for Reqwest {
    async fn post_json(&self, url: &str, body: &Value) -> Result<HttpResponse, TransportError> {
        let response = self.0.post(url).json(body).send().await?;
        let status = response.status().as_u16();
        Ok(HttpResponse::new(status, response.text().await?))
    }
}

let moamalat = MoamalatPay::new(Config::from_env(), Reqwest(reqwest::Client::new()));

let transaction = moamalat.transaction("224601434990", "475217323").await?;
transaction.check_approved(Some(1000), Some("639499XXXXXX2740"));
transaction.get("CardNo");
transaction.response();

let refund = moamalat.refund_by_system_reference("1233317", 500).await?;
refund.ref_number();
moamalat.refund_by_network_reference("224601434990", 500).await?;
```

| PHP | Rust |
| --- | --- |
| `new Transaction($networkRef, $merchantRef)` | `moamalat.transaction(network_ref, merchant_ref)` (pass `""` to match one reference) |
| `getAll()`, `get($key)`, `getWithDefault($key, $default)` | `all()`, `get(key)`, `get(key).unwrap_or(default)` |
| `getResponse()` | `response()` |
| `checkApproved($amount, $card)` | `check_approved(Some(amount), Some(card))`, `is_approved()` |
| `MoamalatPayRefund::refundBySystemReference`, `refundByNetworkReference` | `refund_by_system_reference`, `refund_by_network_reference` |
| `getRefNumber()` | `ref_number()` |

Where PHP throws `Exception($response['Message'])`, the client returns an `Error`:
`Gateway(status, message)` for a status other than 200, `NotFound(message)` when the lookup does
not match exactly one transaction, `Declined(message)` for `Success: false`, `Transport` when no
response arrived, plus `MissingCredential` and `InvalidKey` before anything is sent.
`error.gateway_message()` returns Moamalat's `Message`.

`with_clock(|| unix_time)` replaces the system clock that dates `DateTimeLocalTrxn`.

## Notifications

```rust
use moamalat_pay::{Notification, TransactionType};

let notification = Notification::from_json(body)?;
if notification.verify(&config) && notification.is_approved() {
    match notification.transaction_type() {
        Some(TransactionType::Sale) => {}
        Some(TransactionType::Refund | TransactionType::VoidSale | TransactionType::VoidRefund) => {}
        None => {}
    }
}
```

`Notification::from_pairs` accepts form fields. `config.allows_ip(ip)` applies
`notification.allowed_ips`. Moamalat's servers should be the only allowed addresses in production.

## Laravel for Rust

```rust
use moamalat_pay::laravel::MoamalatPayServiceProvider;

laravel::Application::configure()
    .with_providers(|providers| {
        providers.add(MoamalatPayServiceProvider::new());
    })
    .create();
```

The provider registers:

- The `moamalat_pay::Config` section, read from the variables above. Change it in a config callback
  with `config.section_mut::<moamalat_pay::Config>()`.
- A shared `moamalat_pay::laravel::Client` (`MoamalatPay<LaravelTransport>`), so `Inject<Client>`
  works in handlers and jobs, and `laravel::http::client::fake()` answers its requests in tests.
- `GET /api/moamalat-pay/securekey`, validated like the PHP form request (`MID` and `TID` must
  match the configuration, `amount` is an integer of at least 1), answering
  `{"secureHash", "DateTimeLocalTrxn"}`.
- `POST /api/moamalat-pay/notify`, which rejects addresses outside `allowed_ips` with `403`, stores the
  notification (with `database`), dispatches the events below and answers
  `{"Message": "Success", "Success": true}`.
- With `database`, the migration `2022_09_12_000000_create_moamalat_pay_notifications_table`, the
  same name and schema as the PHP migration, so a database the PHP app already migrated skips it.

| PHP event | Rust event | When |
| --- | --- | --- |
| `VerfiedTransaction` | `VerifiedTransaction` | The `SecureHash` verified. |
| `UnverfiedTransaction` | `UnverifiedTransaction` | It did not. Do not trust the fields. |
| `ApprovedTransaction` | `ApprovedTransaction` | Verified and `ActionCode` is `"00"`. |
| `ApprovedSaleTransaction` | `ApprovedSaleTransaction` | ...and `TxnType` is 1. |
| `ApprovedRefundTransaction` | `ApprovedRefundTransaction` | ...and `TxnType` is 2. |
| `ApprovedVoidSaleTransaction` | `ApprovedVoidSaleTransaction` | ...and `TxnType` is 3. |
| `ApprovedVoidRefundTransaction` | `ApprovedVoidRefundTransaction` | ...and `TxnType` is 4. |
| `DisallowedRequestEvent` | `DisallowedRequest` | The sender's address is not allowed. |

Each transaction event dereferences to a `ReceivedNotification` with `id()` (the stored row, with
`database`), `notification()`, `verified()` and `ip()`.

```rust
use laravel::event::Event;
use moamalat_pay::laravel::ApprovedSaleTransaction;

async fn credit_order(event: Event<ApprovedSaleTransaction>) -> laravel::Result<()> {
    let reference = event.notification().text("MerchantReference");
    Ok(())
}
```

`without_routes()` leaves routing to the application, which can mount `moamalat_pay::laravel::secure_key`
and `notify` itself. `without_migrations()` skips the migration, for a custom
`with_notification_table`. `without_storage()` only dispatches events.

## Differences from the PHP package

The hashes, request bodies, config keys, routes, events and table are the same. These behaviors
differ on purpose:

- A notification never verifies without a notification key. PHP signs with an empty key when
  `MOAMALATPAY_NOTIFICATION_KEY` is unset, so anyone could forge an approved notification.
- API calls and secure hashes fail with `MissingCredential` or `InvalidKey` instead of signing with an
  empty key or throwing a PHP warning.
- The secure hash endpoint compares `MID` and `TID` as strings, not with PHP's loose `!=`, and hashes
  the canonical amount (`+5` becomes `5`).
- Laravel for Rust 0.2 has no route names, so `generate-securekey.route_name` and
  `notification.route_name` have no equivalent.
- The `request` column holds the same JSON document, encoded twice as PHP's `array` cast does, but
  with `serde_json` formatting, so non-ASCII text and slashes are not `\u`-escaped.
- No Blade component or stored-notification model: use `lightbox::*` and the query builder.

## Testing

```sh
cargo test
cargo test --features laravel
cargo test --all-features
```

No test calls Moamalat: the core tests use a fake `Transport` and the Laravel tests use
`laravel::http::client::fake()`.

`tests/fixtures/php-vectors.json` holds hashes, request bodies, notification verdicts and float
conversions produced by the PHP package itself. `scripts/php-vectors.php` boots a Laravel app that
has `alifaraun/laravel-moamalat-pay` installed, calls its `ConfigController`, `Transaction`, `Refund`
and `NotificationController` (with `Http::fake()`), and prints the vectors. To refresh them:

```sh
php scripts/php-vectors.php /path/to/laravel-app > tests/fixtures/php-vectors.json
cargo test --test php_vectors
```

CI does this against the latest release of the PHP package on every run.

## Credits

- [Ali Faraun](https://github.com/alifaraun), author of the PHP package this crate ports.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
