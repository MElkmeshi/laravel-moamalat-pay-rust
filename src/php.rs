use serde_json::Value;

pub(crate) fn scalar_string(value: Option<&Value>) -> Option<String> {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => Some(String::new()),
        Some(Value::Bool(true)) => Some("1".to_owned()),
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => {
            Some(match (number.as_i64(), number.as_u64(), number.as_f64()) {
                (Some(integer), _, _) => integer.to_string(),
                (None, Some(integer), _) => integer.to_string(),
                (None, None, Some(float)) => float_string(float),
                (None, None, None) => number.to_string(),
            })
        }
        Some(Value::Array(_) | Value::Object(_)) => None,
    }
}

pub(crate) fn float_string(float: f64) -> String {
    if float.is_nan() {
        return "NAN".to_owned();
    }
    if float.is_infinite() {
        return if float.is_sign_negative() {
            "-INF"
        } else {
            "INF"
        }
        .to_owned();
    }
    if float == 0.0 {
        return if float.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }

    let scientific = format!("{float:.13e}");
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("scientific formatting always has an exponent");
    let exponent: i32 = exponent.parse().expect("the exponent is an integer");
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let digits = mantissa.trim_start_matches('-').replace('.', "");
    let digits = digits.trim_end_matches('0');

    if !(-4..14).contains(&exponent) {
        let fraction = if digits.len() > 1 { &digits[1..] } else { "0" };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        return format!(
            "{sign}{}.{fraction}E{exponent_sign}{}",
            &digits[..1],
            exponent.unsigned_abs()
        );
    }

    let point = usize::try_from(exponent + 1).unwrap_or(0);
    if exponent < 0 {
        let zeros = "0".repeat(exponent.unsigned_abs() as usize - 1);
        format!("{sign}0.{zeros}{digits}")
    } else if digits.len() <= point {
        format!("{sign}{digits}{}", "0".repeat(point - digits.len()))
    } else {
        format!("{sign}{}.{}", &digits[..point], &digits[point..])
    }
}

pub(crate) fn loosely_equals_number(value: Option<&Value>, expected: f64) -> bool {
    match value {
        Some(Value::Number(number)) => number.as_f64() == Some(expected),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok() == Some(expected),
        Some(Value::Bool(flag)) => *flag == (expected != 0.0),
        _ => false,
    }
}

pub(crate) fn truthy(value: &str) -> bool {
    !value.is_empty() && value != "0"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scalars_convert_the_way_php_interpolates_them() {
        assert_eq!(scalar_string(None).as_deref(), Some(""));
        assert_eq!(scalar_string(Some(&json!(null))).as_deref(), Some(""));
        assert_eq!(scalar_string(Some(&json!(true))).as_deref(), Some("1"));
        assert_eq!(scalar_string(Some(&json!(false))).as_deref(), Some(""));
        assert_eq!(scalar_string(Some(&json!(434))).as_deref(), Some("434"));
        assert_eq!(
            scalar_string(Some(&json!(u64::MAX))).as_deref(),
            Some("18446744073709551615")
        );
        assert_eq!(scalar_string(Some(&json!(["a"]))), None);
        assert_eq!(scalar_string(Some(&json!({"a": 1}))), None);
    }

    #[test]
    fn loose_numeric_comparison_accepts_numeric_strings_and_numbers() {
        assert!(loosely_equals_number(Some(&json!(1)), 1.0));
        assert!(loosely_equals_number(Some(&json!("1")), 1.0));
        assert!(loosely_equals_number(Some(&json!("1.0")), 1.0));
        assert!(loosely_equals_number(Some(&json!(true)), 1.0));
        assert!(!loosely_equals_number(Some(&json!(0)), 1.0));
        assert!(!loosely_equals_number(Some(&json!("one")), 1.0));
        assert!(!loosely_equals_number(None, 1.0));
    }
}
