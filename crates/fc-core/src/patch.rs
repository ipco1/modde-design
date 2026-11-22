//! Helpers for "patch" command fields: an absent field leaves the value alone.
//!
//! A clearable field is `Option<Option<T>>` with
//! `#[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]`:
//! absent = keep, `null` = clear, a value = set.

use serde::{Deserialize, Deserializer};

/// Deserializes a present field (`null` or a value) as `Some(..)`; `#[serde(default)]` makes an absent one `None`.
pub fn clearable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Writes `value` into `target` when the patch has one.
pub fn set<T: Clone>(target: &mut T, value: &Option<T>) {
    if let Some(value) = value {
        *target = value.clone();
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Args {
        #[serde(default, deserialize_with = "super::clearable")]
        cover: Option<Option<String>>,
    }

    #[test]
    fn absent_null_and_value_mean_keep_clear_and_set() {
        let parse = |json: &str| serde_json::from_str::<Args>(json).unwrap().cover;
        assert_eq!(parse("{}"), None);
        assert_eq!(parse(r#"{"cover": null}"#), Some(None));
        assert_eq!(parse(r#"{"cover": "a.png"}"#), Some(Some("a.png".into())));
    }
}
