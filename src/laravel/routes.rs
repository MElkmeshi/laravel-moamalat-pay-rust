use laravel::container::Inject;
use laravel::event;
use laravel::http::{Json, Request};
use laravel::validation::InvalidInput;
use serde_json::{Map, Value, json};

use super::events::{
    ApprovedRefundTransaction, ApprovedSaleTransaction, ApprovedTransaction,
    ApprovedVoidRefundTransaction, ApprovedVoidSaleTransaction, DisallowedRequest,
    ReceivedNotification, UnverifiedTransaction, VerifiedTransaction,
};
use super::{Client, MoamalatPayServiceProvider};
use crate::{Config, Notification, SecureKey, TransactionType};

#[laravel::query]
struct SecureKeyQuery {
    #[serde(rename = "MID")]
    merchant_id: Option<String>,
    #[serde(rename = "TID")]
    terminal_id: Option<String>,
    amount: Option<String>,
    #[serde(rename = "merchantReference")]
    merchant_reference: Option<String>,
}

/// `GET /api/moamalat-pay/securekey?MID=&TID=&amount=&merchantReference=`: the Lightbox secure hash
/// for `amount` dirhams, after checking MID and TID against the configuration.
pub async fn secure_key(
    client: Inject<Client>,
    request: Request,
) -> laravel::Result<Json<SecureKey>> {
    let query: SecureKeyQuery = request.query().await?;
    let config = client.config();
    let mut errors = InvalidInput::new();

    for (field, given, expected) in [
        ("MID", &query.merchant_id, config.merchant_id()),
        ("TID", &query.terminal_id, config.terminal_id()),
    ] {
        match present(given.as_deref()) {
            None => {
                errors.add(field, format!("The {field} field is required."));
            }
            Some(given) if given != expected => {
                errors.add(field, format!("The {field} is incorrect"));
            }
            Some(_) => {}
        }
    }
    let amount = match present(query.amount.as_deref()).map(parse_integer) {
        None => {
            errors.add("amount", "The amount field is required.");
            None
        }
        Some(None) => {
            errors.add("amount", "The amount field must be an integer.");
            None
        }
        Some(Some(0)) => {
            errors.add("amount", "The amount field must be at least 1.");
            None
        }
        Some(amount) => amount,
    };

    match amount {
        Some(amount) if errors.is_empty() => Ok(Json(client.secure_key(
            amount,
            query.merchant_reference.as_deref().unwrap_or_default(),
        )?)),
        _ => Err(errors.into()),
    }
}

/// `POST /api/moamalat-pay/notify`: records a notification, dispatches the PHP package's events,
/// and answers `{"Message": "Success", "Success": true}`.
pub async fn notify(
    client: Inject<Client>,
    provider: Inject<MoamalatPayServiceProvider>,
    mut request: Request,
) -> laravel::Result<Json<Value>> {
    let ip = request.ip().to_string();
    if !client.config().allows_ip(&ip) {
        event::dispatch(DisallowedRequest::new(ip)).await?;
        return Err(laravel::abort(403));
    }

    request.load_input().await?;
    let fields: Map<String, Value> = request.parse()?;
    let notification = Notification::from_map(fields);
    let verified = client.verify_notification(&notification);

    let id = store(&provider, client.config(), &notification, verified, &ip).await?;

    dispatch_events(ReceivedNotification::new(id, notification, verified, ip)).await?;

    Ok(Json(json!({ "Message": "Success", "Success": true })))
}

#[cfg(feature = "database")]
async fn store(
    provider: &MoamalatPayServiceProvider,
    config: &Config,
    notification: &Notification,
    verified: bool,
    ip: &str,
) -> laravel::Result<Option<i64>> {
    if provider.stores_notifications() {
        super::storage::store(config, notification, verified, ip)
            .await
            .map(Some)
    } else {
        Ok(None)
    }
}

#[cfg(not(feature = "database"))]
#[allow(clippy::unused_async)]
async fn store(
    _: &MoamalatPayServiceProvider,
    _: &Config,
    _: &Notification,
    _: bool,
    _: &str,
) -> laravel::Result<Option<i64>> {
    Ok(None)
}

async fn dispatch_events(received: ReceivedNotification) -> laravel::Result<()> {
    if !received.verified() {
        return event::dispatch(UnverifiedTransaction::new(received)).await;
    }

    event::dispatch(VerifiedTransaction::new(received.clone())).await?;
    if !received.notification().is_approved() {
        return Ok(());
    }
    event::dispatch(ApprovedTransaction::new(received.clone())).await?;

    match received.notification().transaction_type() {
        Some(TransactionType::Sale) => {
            event::dispatch(ApprovedSaleTransaction::new(received)).await
        }
        Some(TransactionType::Refund) => {
            event::dispatch(ApprovedRefundTransaction::new(received)).await
        }
        Some(TransactionType::VoidSale) => {
            event::dispatch(ApprovedVoidSaleTransaction::new(received)).await
        }
        Some(TransactionType::VoidRefund) => {
            event::dispatch(ApprovedVoidRefundTransaction::new(received)).await
        }
        None => Ok(()),
    }
}

fn present(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn parse_integer(value: &str) -> Option<u64> {
    let digits = value.trim();
    let digits = digits.strip_prefix('+').unwrap_or(digits);
    let canonical = digits.len() == 1 || !digits.starts_with('0');

    if canonical && !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit()) {
        digits.parse().ok()
    } else {
        None
    }
}
