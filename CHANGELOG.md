# Changelog

All notable changes to `laravel-moamalat-pay` are documented in this file.

## 0.1.0 - Unreleased

- Framework-independent core: configuration from the PHP package's `MOAMALATPAY_*` variables,
  Lightbox secure hashes and checkout payloads, `FilterTransactions` lookups, refunds by system
  or network reference, and notification `SecureHash` verification.
- Secure hashes and request bodies verified byte-for-byte against `alifaraun/laravel-moamalat-pay`.
- `laravel` feature: a Laravel for Rust service provider with the secure hash and notification
  routes, the PHP package's events, and an HTTP transport on Laravel for Rust's client.
- `database` feature: the PHP package's `moamalat_pay_notifications` migration and storage.
