use laravel::db::{self, values};

use crate::{Config, Notification};

laravel::db::migrations!(fn embedded = "database/migrations");

pub(super) fn migrations() -> db::Migrations {
    embedded()
}

pub(super) async fn store(
    config: &Config,
    notification: &Notification,
    verified: bool,
    ip: &str,
) -> laravel::Result<i64> {
    let field = |name: &str| notification.text(name);
    let request = serde_json::Value::String(
        serde_json::Value::Object(notification.fields().clone()).to_string(),
    )
    .to_string();
    let now = laravel::now().timestamp();

    db::table(config.notification_table())
        .insert_get_id(
            values! {
                MerchantId: field("MerchantId"),
                TerminalId: field("TerminalId"),
                DateTimeLocalTrxn: field("DateTimeLocalTrxn"),
                TxnType: field("TxnType"),
                Message: field("Message"),
                PaidThrough: field("PaidThrough"),
                SystemReference: field("SystemReference"),
                NetworkReference: field("NetworkReference"),
                MerchantReference: field("MerchantReference"),
                Amount: field("Amount"),
                Currency: field("Currency"),
                PayerAccount: field("PayerAccount"),
                PayerName: field("PayerName"),
                ActionCode: field("ActionCode"),
                request: request,
                ip: ip,
                verified: verified,
                created_at: now,
                updated_at: now,
            },
            "id",
        )
        .await
}
