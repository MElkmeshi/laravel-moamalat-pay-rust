//! HMAC-SHA256 secure hashes, built exactly as the PHP package builds them.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::Error;

type HmacSha256 = Hmac<Sha256>;

/// Decode a secure key the way PHP's `hex2bin` does: an even number of hexadecimal digits in
/// either case.
pub fn decode_key(key: &str) -> Result<Vec<u8>, Error> {
    if !key.len().is_multiple_of(2) {
        return Err(Error::InvalidKey);
    }

    key.as_bytes()
        .chunks(2)
        .map(|pair| Some(nibble(pair[0])? << 4 | nibble(pair[1])?))
        .collect::<Option<Vec<u8>>>()
        .ok_or(Error::InvalidKey)
}

pub(crate) fn decode_notification_key(key: &str) -> Option<Vec<u8>> {
    key.as_bytes()
        .chunks(2)
        .map(|pair| Some(nibble(pair[0])? << 4 | pair.get(1).map_or(Some(0), |&low| nibble(low))?))
        .collect()
}

/// The lowercase hexadecimal HMAC-SHA256 of `message`, as PHP's `hash_hmac('sha256', ...)` returns it.
///
/// # Panics
///
/// Never: HMAC accepts keys of any length.
#[must_use]
pub fn sign(key: &[u8], message: &str) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(message.as_bytes());

    mac.finalize()
        .into_bytes()
        .iter()
        .flat_map(|byte| {
            [
                DIGITS[usize::from(byte >> 4)],
                DIGITS[usize::from(byte & 0x0f)],
            ]
        })
        .map(char::from)
        .collect()
}

/// The string the Lightbox checkout hash signs.
#[must_use]
pub fn checkout_message(
    amount: u64,
    date_time_local_trxn: u64,
    merchant_id: &str,
    merchant_reference: &str,
    terminal_id: &str,
) -> String {
    format!(
        "Amount={amount}&DateTimeLocalTrxn={date_time_local_trxn}&MerchantId={merchant_id}&MerchantReference={merchant_reference}&TerminalId={terminal_id}"
    )
}

/// The string that `FilterTransactions` and `RefundTransaction` requests sign.
#[must_use]
pub fn api_message(date_time_local_trxn: u64, merchant_id: &str, terminal_id: &str) -> String {
    format!(
        "DateTimeLocalTrxn={date_time_local_trxn}&MerchantId={merchant_id}&TerminalId={terminal_id}"
    )
}

/// The string a notification's `SecureHash` signs.
#[must_use]
pub fn notification_message(
    amount: &str,
    currency: &str,
    date_time_local_trxn: &str,
    merchant_id: &str,
    terminal_id: &str,
) -> String {
    format!(
        "Amount={amount}&Currency={currency}&DateTimeLocalTrxn={date_time_local_trxn}&MerchantId={merchant_id}&TerminalId={terminal_id}"
    )
}

pub(crate) fn verify_uppercase(key: &[u8], message: &str, provided: &str) -> bool {
    let expected = sign(key, message).to_ascii_uppercase();
    let provided = provided.to_ascii_uppercase();

    expected.len() == provided.len()
        && expected
            .bytes()
            .zip(provided.bytes())
            .fold(0, |difference, (left, right)| difference | (left ^ right))
            == 0
}

fn nibble(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_decode_like_hex2bin() {
        assert_eq!(decode_key("0aFf").unwrap(), [0x0a, 0xff]);
        assert_eq!(decode_key("").unwrap(), Vec::<u8>::new());
        assert!(decode_key("abc").is_err());
        assert!(decode_key("zz").is_err());
    }

    #[test]
    fn notification_keys_decode_like_pack_h() {
        assert_eq!(decode_notification_key("abc").unwrap(), [0xab, 0xc0]);
        assert_eq!(decode_notification_key("").unwrap(), Vec::<u8>::new());
        assert_eq!(decode_notification_key("zz12"), None);
    }

    #[test]
    fn signs_the_rfc_4231_vector() {
        assert_eq!(
            sign(&[0x0b; 20], "Hi There"),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    #[test]
    fn verification_ignores_case_and_rejects_other_lengths() {
        let signature = sign(b"key", "message");

        assert!(verify_uppercase(b"key", "message", &signature));
        assert!(verify_uppercase(
            b"key",
            "message",
            &signature.to_ascii_uppercase()
        ));
        assert!(!verify_uppercase(b"key", "message", &signature[1..]));
        assert!(!verify_uppercase(b"key", "other", &signature));
    }
}
