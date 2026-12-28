//! Port of `com.unifocus.tbx.core.JSONUtils`'s id-list half.
//!
//! Ground truth:
//! `~/workspace/unifocus/legacy-tbx-10.0/legacy-tbx-core/src/main/java/com/unifocus/tbx/core/JSONUtils.java`.
//!
//! Rules carry multi-select settings — which earning types, which holiday
//! types, which jobs — as a JSON array of ids in a single parameter string:
//! `["<uuid>", ...]`. Thirty-six call sites across the tree, all of this one shape.
//!
//! A malformed or missing list configures the rule with nothing selected.

use crate::rules::params::RuleParams;
use std::str::FromStr;

/// The ID list a rule parameter holds: `["<uuid>", ...]`.
///
/// A missing, empty or malformed value is an empty list, and one bad element
/// empties the whole list.
pub fn ids_for_key<T: FromStr>(key: &str, params: &RuleParams) -> Vec<T> {
    params.get(key).map(id_list).unwrap_or_default()
}

/// Parse a JSON array of ID strings, as [`ids_for_key`] does.
pub fn id_list<T: FromStr>(value: &str) -> Vec<T> {
    serde_json::from_str::<Vec<String>>(value)
        .ok()
        .and_then(|elements| elements.iter().map(|e| e.parse().ok()).collect())
        .unwrap_or_default()
}

/// Parse a JSON array of ID strings, refusing malformed input.
///
/// # Panics
///
/// If the value is not a JSON array of IDs, so that a corrupt parameter aborts
/// the calculation.
pub fn ids_from_json<T: FromStr>(value: &str) -> Vec<T> {
    serde_json::from_str::<Vec<String>>(value)
        .unwrap_or_else(|_| panic!("rule parameter is not a JSON array of IDs: {value:?}"))
        .iter()
        .map(|element| {
            element
                .parse()
                .unwrap_or_else(|_| panic!("JSON array element is not an ID: {element}"))
        })
        .collect()
}

/// A list of numbers that are not IDs, refusing malformed input.
///
/// # Panics
///
/// If the value is not a JSON array of numbers.
pub fn ints_from_json(value: &str) -> Vec<i32> {
    serde_json::from_str::<Vec<serde_json::Value>>(value)
        .unwrap_or_else(|_| panic!("rule parameter is not a JSON array: {value:?}"))
        .iter()
        .map(|element| {
            element_as_int(element)
                .unwrap_or_else(|| panic!("JSON array element is not an integer: {element}"))
        })
        .collect()
}

/// A list of numbers that are not IDs, such as days of the week: `"[2,3]"`.
///
/// Numbers may be quoted and are truncated toward zero. A missing or malformed
/// value, or one bad element, is an empty list.
pub fn ints_for_key(key: &str, params: &RuleParams) -> Vec<i32> {
    params.get(key).map(int_list).unwrap_or_default()
}

fn int_list(value: &str) -> Vec<i32> {
    serde_json::from_str::<Vec<serde_json::Value>>(value)
        .ok()
        .and_then(|elements| elements.iter().map(element_as_int).collect())
        .unwrap_or_default()
}

fn element_as_int(element: &serde_json::Value) -> Option<i32> {
    match element {
        serde_json::Value::Number(number) => number.as_f64().map(|value| value as i32),
        serde_json::Value::String(text) => text.parse::<f64>().ok().map(|value| value as i32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use ids::JobId;
    use super::*;
    use crate::rule_params;

    const ONE: &str = "00000000-0000-0000-0000-000000000001";

    #[test]
    fn a_json_array_of_ids_parses() {
        assert_eq!(id_list::<JobId>(&format!("[\"{ONE}\"]")), vec![JobId::from_u128(1)]);
        assert_eq!(id_list::<JobId>("[]"), Vec::new());
    }

    #[test]
    fn a_bad_list_or_element_is_an_empty_list() {
        assert_eq!(id_list::<JobId>("not json"), Vec::new());
        assert_eq!(id_list::<JobId>("[1,2]"), Vec::new());
        assert_eq!(id_list::<JobId>(&format!("[\"{ONE}\",\"x\"]")), Vec::new());
    }

    #[test]
    fn a_missing_key_is_an_empty_list() {
        assert_eq!(ids_for_key::<JobId>("missing", &RuleParams::new()), Vec::new());
    }

    #[test]
    #[should_panic(expected = "not an integer")]
    fn the_unchecked_integer_parser_rejects_a_bad_element() {
        let _ = ints_from_json("[1,\"x\"]");
    }

    #[test]
    #[should_panic(expected = "not a JSON array")]
    fn the_unchecked_parser_rejects_malformed_json() {
        let _ = ids_from_json::<JobId>("not json");
    }

    #[test]
    #[should_panic(expected = "not an ID")]
    fn the_unchecked_parser_rejects_a_bad_element() {
        let _ = ids_from_json::<JobId>("[\"x\"]");
    }

    #[test]
    fn numbers_that_are_not_ids_are_read_as_integers() {
        let params = rule_params! { "days" => "[2,\"3\",4.7]" };

        assert_eq!(ints_for_key("days", &params), vec![2, 3, 4]);
        assert_eq!(ints_for_key("missing", &params), Vec::<i32>::new());
    }
}
