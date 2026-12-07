//! The service provider, routes and events inside a Laravel for Rust application.

mod common;

use common::vectors;
use laravel::Application;
use laravel::config::Env;
use laravel::event;
use laravel::http::client;
use laravel::testing::MakesHttpRequests;
use moamalat_pay::laravel::{
    ApprovedRefundTransaction, ApprovedSaleTransaction, ApprovedTransaction,
    ApprovedVoidRefundTransaction, ApprovedVoidSaleTransaction, Client, DisallowedRequest,
    LaravelTransport, MoamalatPayServiceProvider, UnverifiedTransaction, VerifiedTransaction,
};
use moamalat_pay::{Config, MoamalatPay};
use serde_json::{Value, json};

const MERCHANT_ID: &str = "10004188779";
const TERMINAL_ID: &str = "49077229";
const KEY: &str = "39353638663431622D303136622D343235322D623330632D383361633838383965373965";

fn builder() -> laravel::foundation::ApplicationBuilder {
    Application::configure()
        .replace_env(Env::default())
        .with_envs([
            ("MOAMALATPAY_MID", MERCHANT_ID),
            ("MOAMALATPAY_TID", TERMINAL_ID),
            ("MOAMALATPAY_KEY", KEY),
            ("MOAMALATPAY_NOTIFICATION_KEY", KEY),
            ("MOAMALATPAY_PRODUCTION", "false"),
        ])
        .with_providers(|providers| {
            providers.add(MoamalatPayServiceProvider::new().without_storage());
        })
}

fn app() -> Application {
    builder().create()
}

fn frozen() -> Application {
    let date_time = vectors()["checkouts"][0]["date_time_local_trxn"]
        .as_u64()
        .unwrap();
    builder()
        .with_services(move |services| {
            let config = services.config().section::<Config>().clone();
            services
                .instance(MoamalatPay::new(config, LaravelTransport).with_clock(move || date_time));
        })
        .create()
}

fn without_routes() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_providers(|providers| {
            providers.add(MoamalatPayServiceProvider::new().without_routes());
        })
        .create()
}

fn restricted() -> Application {
    builder()
        .with_config(|config, _| {
            let section = config.section_mut::<Config>();
            *section = section.clone().with_allowed_ips(["10.0.0.1"]);
        })
        .create()
}

fn notification(overrides: &Value) -> Value {
    let mut body: Value =
        serde_json::from_str(vectors()["notifications"][0]["body"].as_str().unwrap()).unwrap();
    for (key, value) in overrides.as_object().unwrap() {
        body[key] = value.clone();
    }
    body
}

#[laravel::test(app = app)]
fn the_provider_reads_the_php_environment_variables() {
    let config = laravel::config().section::<Config>().clone();

    assert_eq!(config.merchant_id(), MERCHANT_ID);
    assert_eq!(config.terminal_id(), TERMINAL_ID);
    assert_eq!(config.key(), KEY);
    assert_eq!(config.notification_key(), Some(KEY));
    assert!(!config.is_production());
}

#[laravel::test(app = frozen)]
async fn the_secure_key_endpoint_matches_php(app: Application) {
    let vector = &vectors()["checkouts"][0];
    let response = app
        .get(format!("/api/moamalat-pay/securekey?MID={MERCHANT_ID}&TID={TERMINAL_ID}&amount=1000&merchantReference=475217323"))
        .await;

    response.assert_status(200);
    assert_eq!(
        response.json(),
        json!({"secureHash": vector["secure_hash"], "DateTimeLocalTrxn": vector["date_time_local_trxn"]})
    );
}

#[laravel::test(app = app)]
async fn the_secure_key_endpoint_validates_like_php(app: Application) {
    let response = app
        .get("/api/moamalat-pay/securekey")
        .header("accept", "application/json")
        .await;
    response.assert_status(422);
    let errors = &response.json()["errors"];
    assert_eq!(errors["MID"], json!(["The MID field is required."]));
    assert_eq!(errors["TID"], json!(["The TID field is required."]));
    assert_eq!(errors["amount"], json!(["The amount field is required."]));

    let response = app
        .get("/api/moamalat-pay/securekey?MID=100000009&TID=400000029&amount=1000")
        .header("accept", "application/json")
        .await;
    response.assert_status(422);
    let errors = &response.json()["errors"];
    assert_eq!(errors["MID"], json!(["The MID is incorrect"]));
    assert_eq!(errors["TID"], json!(["The TID is incorrect"]));

    for (amount, message) in [
        ("abc", "The amount field must be an integer."),
        ("0", "The amount field must be at least 1."),
        ("1.5", "The amount field must be an integer."),
    ] {
        let response = app
            .get(format!(
                "/api/moamalat-pay/securekey?MID={MERCHANT_ID}&TID={TERMINAL_ID}&amount={amount}"
            ))
            .header("accept", "application/json")
            .await;
        response.assert_status(422);
        assert_eq!(
            response.json()["errors"]["amount"],
            json!([message]),
            "{amount}"
        );
    }
}

#[laravel::test(app = app)]
async fn an_approved_sale_dispatches_the_php_events(app: Application) {
    let events = event::fake();

    app.post("/api/moamalat-pay/notify")
        .json(notification(&json!({})))
        .await
        .assert_status(200)
        .assert_json(json!({"Message": "Success", "Success": true}));

    events.assert_dispatched_times::<VerifiedTransaction>(1);
    events.assert_dispatched_times::<ApprovedTransaction>(1);
    events.assert_dispatched_times::<ApprovedSaleTransaction>(1);
    events.assert_dispatched_where::<ApprovedSaleTransaction>(|event| {
        event.verified()
            && event.ip() == "127.0.0.1"
            && event.notification().text("Amount").as_deref() == Some("1000")
    });
    events.assert_not_dispatched::<ApprovedRefundTransaction>();
    events.assert_not_dispatched::<ApprovedVoidSaleTransaction>();
    events.assert_not_dispatched::<ApprovedVoidRefundTransaction>();
    events.assert_not_dispatched::<UnverifiedTransaction>();
    events.assert_not_dispatched::<DisallowedRequest>();
}

#[laravel::test(app = app)]
async fn each_transaction_type_dispatches_its_own_event(app: Application) {
    for kind in [2, 3, 4] {
        let events = event::fake();
        app.post("/api/moamalat-pay/notify")
            .json(notification(&json!({"TxnType": kind})))
            .await
            .assert_status(200);

        events.assert_dispatched_times::<VerifiedTransaction>(1);
        events.assert_dispatched_times::<ApprovedTransaction>(1);
        events.assert_not_dispatched::<ApprovedSaleTransaction>();
        assert_eq!(
            events.dispatched::<ApprovedRefundTransaction>().len(),
            usize::from(kind == 2)
        );
        assert_eq!(
            events.dispatched::<ApprovedVoidSaleTransaction>().len(),
            usize::from(kind == 3)
        );
        assert_eq!(
            events.dispatched::<ApprovedVoidRefundTransaction>().len(),
            usize::from(kind == 4)
        );
    }
}

#[laravel::test(app = app)]
async fn a_declined_transaction_is_verified_but_not_approved(app: Application) {
    let body = notification(&json!({"ActionCode": "05", "Message": "Declined"}));
    let events = event::fake();

    app.post("/api/moamalat-pay/notify")
        .json(body)
        .await
        .assert_status(200);

    events.assert_dispatched_times::<VerifiedTransaction>(1);
    events.assert_not_dispatched::<ApprovedTransaction>();
}

#[laravel::test(app = app)]
async fn a_forged_notification_is_unverified(app: Application) {
    let events = event::fake();

    app.post("/api/moamalat-pay/notify")
        .json(notification(
            &json!({"SecureHash": "Invaild hash for testing unverfied"}),
        ))
        .await
        .assert_status(200)
        .assert_json(json!({"Message": "Success", "Success": true}));

    events.assert_dispatched_times::<UnverifiedTransaction>(1);
    events.assert_not_dispatched::<VerifiedTransaction>();
    events.assert_not_dispatched::<ApprovedTransaction>();
    events.assert_not_dispatched::<ApprovedSaleTransaction>();
}

#[laravel::test(app = restricted)]
async fn notifications_from_other_addresses_are_forbidden(app: Application) {
    let events = event::fake();

    app.post("/api/moamalat-pay/notify")
        .json(notification(&json!({})))
        .await
        .assert_status(403);

    events.assert_dispatched_times::<DisallowedRequest>(1);
    events.assert_dispatched_where::<DisallowedRequest>(|event| event.ip() == "127.0.0.1");
    events.assert_not_dispatched::<VerifiedTransaction>();
    events.assert_not_dispatched::<UnverifiedTransaction>();

    let events = event::fake();
    app.post("/api/moamalat-pay/notify")
        .with_ip([10, 0, 0, 1])
        .json(notification(&json!({})))
        .await
        .assert_status(200);
    events.assert_dispatched_times::<VerifiedTransaction>(1);
}

#[laravel::test(app = app)]
async fn the_registered_client_sends_through_the_laravel_http_client(
    app: Application,
) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "tnpg.moamalat.net/cube/paylink.svc/api/FilterTransactions",
            json!({
                "TotalCountAllTransaction": 1,
                "Transactions": [{"DateTransactions": [{"Status": "Approved", "AmountTrxn": "1000", "CardNo": "639499XXXXXX2740"}]}]
            }),
        )
        .with(
            "tnpg.moamalat.net/cube/paylink.svc/api/RefundTransaction",
            client::response().status(401).json(json!({"Message": "Authentication failed."})),
        )
        .prevent_stray_requests();
    let pay = app.resolve::<Client>().await;

    let transaction = pay.transaction("224601434990", "475217323").await?;
    assert!(transaction.check_approved(Some(1000), Some("639499XXXXXX2740")));
    let error = pay
        .refund_by_system_reference("1233317", 500)
        .await
        .unwrap_err();
    assert_eq!(error.gateway_message(), Some("Authentication failed."));

    http.assert_sent_count(2);
    http.assert_sent(|request| {
        let body: Value = request.json().unwrap();
        body["MerchantId"] == MERCHANT_ID
            && body["MerchantReference"] == "475217323"
            && body["SecureHash"]
                .as_str()
                .is_some_and(|hash| hash.len() == 64)
    });
    Ok(())
}

#[laravel::test(app = without_routes)]
async fn applications_can_mount_the_routes_themselves(app: Application) {
    app.post("/api/moamalat-pay/notify")
        .json(json!({}))
        .await
        .assert_status(404);
    app.get("/api/moamalat-pay/securekey")
        .await
        .assert_status(404);
    assert_eq!(app.config().section::<Config>().merchant_id(), "");
}
