//! Secure hashes and request bodies checked against vectors produced by the PHP package.

mod common;

use common::{FakeTransport, credentials, vectors};
use moamalat_pay::{Checkout, MoamalatPay, Notification, SecureKey};
use serde_json::{Value, json};

fn php_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[test]
fn lightbox_hashes_match_the_php_secure_key_endpoint() {
    let vectors = vectors();
    let checkouts = vectors["checkouts"].as_array().unwrap();
    assert_ne!(checkouts.len(), 0);

    for vector in checkouts {
        let config = credentials(&vectors, vector["credentials"].as_str().unwrap());
        let amount = vector["amount"].as_u64().unwrap();
        let reference = vector["merchant_reference"].as_str().unwrap();
        let date_time = vector["date_time_local_trxn"].as_u64().unwrap();
        let expected = vector["secure_hash"].as_str().unwrap();

        let key = SecureKey::generate(&config, amount, reference, date_time).unwrap();
        assert_eq!(key.secure_hash(), expected, "{vector}");
        assert_eq!(
            serde_json::to_value(&key).unwrap(),
            json!({"secureHash": expected, "DateTimeLocalTrxn": date_time})
        );
        assert_eq!(
            Checkout::new(&config, amount, reference, date_time)
                .unwrap()
                .secure_hash(),
            expected
        );
    }
}

#[tokio::test]
async fn api_requests_match_the_bodies_php_sends() {
    let vectors = vectors();
    let requests = vectors["requests"].as_array().unwrap();
    let names = [
        "package_tests",
        "package_tests",
        "package_tests",
        "lowercase_key",
        "lowercase_key",
        "lowercase_key",
    ];

    for (index, name) in names.iter().enumerate() {
        let expected = &requests[index];
        let date_time = expected["body"]["DateTimeLocalTrxn"].as_u64().unwrap();
        let transport = FakeTransport::default().respond(200, &json!({"Success": true, "RefNumber": "991", "TotalCountAllTransaction": 1, "Transactions": [{"DateTransactions": [{}]}]}),
        );
        let client = MoamalatPay::new(credentials(&vectors, name), transport.clone())
            .with_clock(move || date_time);
        match index % 3 {
            0 => drop(
                client
                    .transaction("224601434990", "475217323")
                    .await
                    .unwrap(),
            ),
            1 => drop(
                client
                    .refund_by_system_reference("1233317", 500)
                    .await
                    .unwrap(),
            ),
            _ => drop(
                client
                    .refund_by_network_reference("224601434990", 250)
                    .await
                    .unwrap(),
            ),
        }

        let (url, body) = transport.sent().pop().unwrap();
        assert_eq!(url, expected["url"].as_str().unwrap());
        let expected_body = expected["body"].as_object().unwrap();
        let body = body.as_object().unwrap();
        assert_eq!(body.len(), expected_body.len(), "{name} request {index}");
        for (key, value) in expected_body {
            assert_eq!(
                php_text(&body[key]),
                php_text(value),
                "{name} request {index}: {key}"
            );
        }
    }

    let production = &requests[6];
    let date_time = production["body"]["DateTimeLocalTrxn"].as_u64().unwrap();
    let transport = FakeTransport::default().respond(
        200,
        &json!({"TotalCountAllTransaction": 1, "Transactions": [{"DateTransactions": [{}]}]}),
    );
    MoamalatPay::new(
        credentials(&vectors, "package_tests").with_production(true),
        transport.clone(),
    )
    .with_clock(move || date_time)
    .transaction("", "only-merchant-reference")
    .await
    .unwrap();
    let (url, body) = transport.sent().pop().unwrap();
    assert_eq!(url, production["url"].as_str().unwrap());
    assert_eq!(&body, &production["body"]);
}

#[test]
fn notification_verdicts_match_the_php_controller() {
    let vectors = vectors();
    for vector in vectors["notifications"].as_array().unwrap() {
        let config = credentials(&vectors, vector["credentials"].as_str().unwrap());
        let notification = Notification::from_json(vector["body"].as_str().unwrap()).unwrap();
        let description = vector["description"].as_str().unwrap();
        let php_verdict = vector["verified"].as_bool().unwrap();

        if description == "hash forged with an empty key" {
            assert!(php_verdict, "PHP accepts hashes made with an empty key");
            assert!(
                !notification.verify(&config),
                "an empty key never verifies here"
            );
            continue;
        }
        assert_eq!(notification.verify(&config), php_verdict, "{description}");
    }
}

#[test]
fn form_encoded_notifications_verify_like_json_ones() {
    let vectors = vectors();
    let config = credentials(&vectors, "package_tests");
    let fixture: Value =
        serde_json::from_str(vectors["notifications"][0]["body"].as_str().unwrap()).unwrap();
    let pairs = fixture
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(key, value)| (key.clone(), php_text(value)));

    assert!(Notification::from_pairs(pairs).verify(&config));
}

#[test]
fn floats_print_the_way_php_casts_them_to_strings() {
    let vectors = vectors();
    let config = moamalat_pay::Config::new("1", "2", "aa").with_notification_key(Some("aa"));

    for vector in vectors["float_strings"].as_array().unwrap() {
        let json = vector["json"].as_str().unwrap();
        let php = vector["php"].as_str().unwrap();
        let notification = Notification::from_json(&format!(r#"{{"Amount":{json}}}"#)).unwrap();

        assert_eq!(notification.text("Amount").as_deref(), Some(php), "{json}");
        let message = moamalat_pay::hash::notification_message(php, "", "", "", "");
        let signed = moamalat_pay::hash::sign(&[0xaa], &message);
        let notification =
            Notification::from_json(&format!(r#"{{"Amount":{json},"SecureHash":"{signed}"}}"#))
                .unwrap();
        assert!(notification.verify(&config), "{json}");
    }
}
