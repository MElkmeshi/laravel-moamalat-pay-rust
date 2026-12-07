//! The transaction and refund APIs against a fake transport.

mod common;

use common::FakeTransport;
use moamalat_pay::{Config, Error, MoamalatPay};
use serde_json::{Value, json};

fn config() -> Config {
    Config::new(
        "10004188779",
        "49077229",
        "39353638663431622D303136622D343235322D623330632D383361633838383965373965",
    )
}

fn found() -> Value {
    json!({
        "Message": null,
        "Success": true,
        "TotalAmountAllTransaction": 1000,
        "TotalAmountTipsTransaction": 0,
        "TotalCountAllTransaction": 1,
        "Transactions": [{
            "Date": "03/09/2022",
            "DateTotalAmount": "1000",
            "DateTransactions": [{
                "AmountTrxn": "1000",
                "CardNo": "639499XXXXXX2740",
                "MerchantReference": "475217323",
                "RRN": "224601434990",
                "ResCodeDesc": "Approved",
                "Status": "Approved",
                "TransactionId": "1233317"
            }]
        }]
    })
}

fn client(transport: &FakeTransport) -> MoamalatPay<FakeTransport> {
    MoamalatPay::new(config(), transport.clone()).with_clock(|| 1_662_169_450)
}

#[tokio::test]
async fn finds_a_transaction_and_reads_its_properties() {
    let transport = FakeTransport::default().respond(200, &found());
    let transaction = client(&transport)
        .transaction("224601434990", "475217323")
        .await
        .unwrap();

    assert_eq!(transaction.get("CardNo"), Some(&json!("639499XXXXXX2740")));
    assert_eq!(transaction.get("Card"), None);
    assert_eq!(transaction.card_number(), Some("639499XXXXXX2740"));
    assert_eq!(
        transaction.network_reference().as_deref(),
        Some("224601434990")
    );
    assert_eq!(transaction.amount(), Some(1000));
    assert_eq!(transaction.status(), Some("Approved"));
    assert_eq!(transaction.response()["TotalCountAllTransaction"], json!(1));
    assert_eq!(transaction.all().len(), 7);
    assert!(transaction.is_approved());
    assert!(transaction.check_approved(Some(1000), None));
    assert!(transaction.check_approved(Some(1000), Some("639499XXXXXX2740")));
    assert!(!transaction.check_approved(Some(2000), Some("639499XXXXXX2740")));
    assert!(!transaction.check_approved(Some(1000), Some("639499XXXXXX0000")));

    let (url, body) = transport.sent().pop().unwrap();
    assert_eq!(
        url,
        "https://tnpg.moamalat.net/cube/paylink.svc/api/FilterTransactions"
    );
    assert_eq!(body["NetworkReference"], "224601434990");
    assert_eq!(body["MerchantReference"], "475217323");
    assert_eq!(body["DisplayLength"], 1);
    assert_eq!(body["DisplayStart"], 0);
    assert_eq!(body["DateTimeLocalTrxn"], 1_662_169_450);
}

#[tokio::test]
async fn a_missing_transaction_reports_moamalats_message() {
    let transport = FakeTransport::default().respond(200, &json!({"Message": "Transaction not found", "Success": true, "TotalCountAllTransaction": 0, "Transactions": []}),
    );
    let error = client(&transport)
        .transaction("testing_not_found", "475217323")
        .await
        .unwrap_err();

    assert!(matches!(error, Error::NotFound(_)));
    assert_eq!(error.to_string(), "Transaction not found");
}

#[tokio::test]
async fn several_matches_are_not_a_transaction() {
    let mut response = found();
    response["TotalCountAllTransaction"] = json!(2);
    let transport = FakeTransport::default().respond(200, &response);

    assert!(matches!(
        client(&transport).transaction("", "475217323").await,
        Err(Error::NotFound(None))
    ));
}

#[tokio::test]
async fn a_string_count_of_one_is_accepted_as_php_does() {
    let mut response = found();
    response["TotalCountAllTransaction"] = json!("1");
    let transport = FakeTransport::default().respond(200, &response);

    assert!(
        client(&transport)
            .transaction("", "475217323")
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn authentication_failures_keep_the_status_and_message() {
    let transport = FakeTransport::default().respond(401, &json!({"Message": "Authentication failed.", "StackTrace": null, "ExceptionType": "System.InvalidOperationException"}),
    );
    let error = client(&transport)
        .transaction("224601434990", "475217323")
        .await
        .unwrap_err();

    assert!(
        matches!(&error, Error::Gateway(401, Some(message)) if message == "Authentication failed.")
    );
    assert_eq!(error.gateway_message(), Some("Authentication failed."));
}

#[tokio::test]
async fn unreadable_and_unreachable_responses_are_errors() {
    let transport = FakeTransport::default()
        .respond_raw(200, "<html>maintenance</html>")
        .respond_raw(502, "Bad gateway")
        .fail("connection refused");
    let client = client(&transport);

    assert!(matches!(
        client.transaction("", "1").await,
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        client.transaction("", "1").await,
        Err(Error::Gateway(502, None))
    ));
    let error = client.transaction("", "1").await.unwrap_err();
    assert!(matches!(error, Error::Transport(_)));
    assert!(std::error::Error::source(&error).is_some());
}

#[tokio::test]
async fn refunds_return_the_new_reference() {
    let transport = FakeTransport::default()
        .respond(
            200,
            &json!({"Message": "Approved", "Success": true, "RefNumber": 991}),
        )
        .respond(
            200,
            &json!({"Message": "Approved", "Success": true, "RefNumber": "992"}),
        );
    let client = client(&transport);

    let refund = client
        .refund_by_system_reference("1233317", 500)
        .await
        .unwrap();
    assert_eq!(refund.ref_number().as_deref(), Some("991"));
    assert_eq!(refund.get("Message"), Some(&json!("Approved")));
    assert_eq!(refund.all().len(), 3);
    let refund = client
        .refund_by_network_reference("224601434990", 250)
        .await
        .unwrap();
    assert_eq!(refund.ref_number().as_deref(), Some("992"));

    let sent = transport.sent();
    assert_eq!(
        sent[0].0,
        "https://tnpg.moamalat.net/cube/paylink.svc/api/RefundTransaction"
    );
    assert_eq!(sent[0].1["SystemReference"], "1233317");
    assert_eq!(sent[0].1["AmountTrxn"], 500);
    assert_eq!(sent[1].1["NetworkReference"], "224601434990");
    assert_eq!(sent[1].1["AmountTrxn"], 250);
}

#[tokio::test]
async fn declined_refunds_are_errors() {
    let transport = FakeTransport::default().respond(
        200,
        &json!({"Message": "Amount exceeds the remaining amount", "Success": false}),
    );
    let error = client(&transport)
        .refund_by_system_reference("1233317", 5000)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Declined(_)));
    assert_eq!(error.to_string(), "Amount exceeds the remaining amount");
}

#[tokio::test]
async fn requests_are_not_sent_without_credentials() {
    let transport = FakeTransport::default();
    let client = MoamalatPay::new(Config::new("1", "2", ""), transport.clone());

    assert!(matches!(
        client.transaction("", "1").await,
        Err(Error::MissingCredential("MOAMALATPAY_KEY"))
    ));
    assert!(matches!(
        client.secure_key(1, ""),
        Err(Error::MissingCredential("MOAMALATPAY_KEY"))
    ));
    assert_eq!(transport.sent().len(), 0);
}

#[test]
fn the_clock_dates_lightbox_signatures() {
    let client = client(&FakeTransport::default());

    assert_eq!(
        client
            .secure_key(1000, "ref")
            .unwrap()
            .date_time_local_trxn(),
        1_662_169_450
    );
    assert_eq!(
        client.checkout(1000, "ref").unwrap().trx_date_time(),
        1_662_169_450
    );
    assert!(MoamalatPay::new(config(), FakeTransport::default()).now() > 1_700_000_000);
}
