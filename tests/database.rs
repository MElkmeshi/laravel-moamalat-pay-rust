//! Notifications stored in the PHP package's table.

mod common;

use common::vectors;
use laravel::Application;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::{db, event};
use moamalat_pay::laravel::{
    ApprovedSaleTransaction, MoamalatPayServiceProvider, UnverifiedTransaction,
};
use serde_json::{Value, json};

const KEY: &str = "39353638663431622D303136622D343235322D623330632D383361633838383965373965";
const TABLE: &str = "moamalat_pay_notifications";

async fn app() -> laravel::Result<(tempfile::TempDir, Application)> {
    let directory = tempfile::tempdir()?;
    let database = format!(
        "sqlite://{}?mode=rwc",
        directory.path().join("app.sqlite").display()
    );
    let app = Application::configure()
        .for_testing(directory.path())
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", database.as_str()),
            ("MOAMALATPAY_MID", "10004188779"),
            ("MOAMALATPAY_TID", "49077229"),
            ("MOAMALATPAY_KEY", KEY),
            ("MOAMALATPAY_NOTIFICATION_KEY", KEY),
        ])
        .with_providers(|providers| {
            providers.add(MoamalatPayServiceProvider::new());
        })
        .create();
    app.boot().await?;
    app.command("migrate --force --no-interaction")
        .await
        .assert_successful();

    Ok((directory, app))
}

fn fixture() -> Value {
    serde_json::from_str(vectors()["notifications"][0]["body"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn notifications_are_stored_like_the_php_model_stores_them() -> laravel::Result<()> {
    let (_directory, app) = app().await?;
    let mut forged = fixture();
    forged["SecureHash"] = json!("forged");
    forged["TxnType"] = json!(2);

    app.scope(async || -> laravel::Result<()> {
        let events = event::fake();
        app.post("/api/moamalat-pay/notify")
            .json(fixture())
            .await
            .assert_status(200);
        app.post("/api/moamalat-pay/notify")
            .json(forged)
            .await
            .assert_status(200);
        events.assert_dispatched_where::<ApprovedSaleTransaction>(|event| event.id() == Some(1));
        events.assert_dispatched_where::<UnverifiedTransaction>(|event| event.id() == Some(2));

        assert_eq!(db::table(TABLE).count().await?, 2);
        let verified: Vec<bool> = db::table(TABLE).order_by("id").pluck("verified").await?;
        assert_eq!(verified, [true, false]);
        let types: Vec<String> = db::table(TABLE).order_by("id").pluck("TxnType").await?;
        assert_eq!(types, ["1", "2"]);
        let amount: Option<String> = db::table(TABLE).value("Amount").await?;
        assert_eq!(amount.as_deref(), Some("1000"));
        let message: Option<String> = db::table(TABLE).value("Message").await?;
        assert_eq!(message.as_deref(), Some("Approved"));
        let ip: Option<String> = db::table(TABLE).value("ip").await?;
        assert_eq!(ip.as_deref(), Some("127.0.0.1"));
        let request: Option<String> = db::table(TABLE).value("request").await?;
        let inner: String = serde_json::from_str(&request.unwrap()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&inner).unwrap(), fixture());
        Ok(())
    })
    .await
}

#[tokio::test]
async fn the_migration_matches_the_php_schema() -> laravel::Result<()> {
    let (_directory, app) = app().await?;

    app.scope(async || -> laravel::Result<()> {
        let columns = db::query!(
            "SELECT name FROM pragma_table_info('moamalat_pay_notifications') ORDER BY cid"
        )
        .select()
        .await?
        .iter()
        .map(|row| row.try_get::<String>("name"))
        .collect::<laravel::Result<Vec<_>>>()?;
        let mut expected = vec!["id".to_owned()];
        expected.extend(
            moamalat_pay::NOTIFICATION_FIELDS
                .iter()
                .map(ToString::to_string),
        );
        expected
            .extend(["request", "ip", "verified", "created_at", "updated_at"].map(str::to_owned));
        assert_eq!(columns, expected);
        let index = db::query!("SELECT name FROM pragma_index_list('moamalat_pay_notifications')")
            .select()
            .await?
            .iter()
            .map(|row| row.try_get::<String>("name"))
            .collect::<laravel::Result<Vec<_>>>()?;
        assert_eq!(index, ["verified_networkRef_merchantRef_mid_tid"]);
        Ok(())
    })
    .await
}
