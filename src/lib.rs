//! Moamalat (Libya) payment gateway for Rust, ported from the PHP package
//! [`alifaraun/laravel-moamalat-pay`](https://github.com/alifaraun/laravel-moamalat-pay).
//!
//! The core works with any framework: [`Config`] holds the credentials, [`SecureKey`] and
//! [`Checkout`] sign Lightbox payments, [`MoamalatPay`] looks transactions up and refunds them
//! through any [`Transport`], and [`Notification`] verifies webhook calls. Every secure hash is
//! byte-for-byte the one the PHP package computes.
//!
//! The `laravel` feature adds a service provider for Laravel for Rust with the PHP package's
//! routes and events, and the `database` feature stores notifications in the PHP package's table.

mod client;
mod config;
mod error;
pub mod hash;
pub mod lightbox;
mod notification;
mod php;
mod refund;
mod transaction;
mod transport;

#[cfg(feature = "laravel")]
pub mod laravel;

pub use client::MoamalatPay;
pub use config::{Config, Environment};
pub use error::Error;
pub use lightbox::{Checkout, SecureKey};
pub use notification::{FIELDS as NOTIFICATION_FIELDS, Notification, TransactionType};
pub use refund::Refund;
pub use transaction::Transaction;
pub use transport::{HttpResponse, Transport, TransportError};
