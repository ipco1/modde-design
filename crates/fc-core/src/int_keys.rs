//! Maps keyed by numbers (`BTreeMap<Id, _>`, `BTreeMap<ColumnId, _>`) that read back wherever they are saved.
//!
//! JSON writes every map key as a string (`{"2": 5}`). Read straight from the text, serde turns `"2"` back into a
//! number. But inside an internally tagged enum (`#[serde(tag = "…")]`: `ComponentRole`, `Trashed`…) or a
//! `#[serde(flatten)]` field, serde first buffers the value and the key stays a string, so a plain `u64` key fails
//! with `invalid type: string "2", expected u64` and the whole `workspace.json` refuses to open. Every saved map
//! with number keys reads its keys with [`btree`], which takes a number or a string holding one.
//!
//! ```ignore
//! #[serde(default, deserialize_with = "crate::int_keys::btree")]
//! pub ids: BTreeMap<Id, Id>,
//! ```

use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

/// Reads a `BTreeMap` whose keys are numbers written as numbers or as strings.
pub fn btree<'de, D, K, V>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: Deserializer<'de>,
    K: From<u64> + Ord,
    V: Deserialize<'de>,
{
    deserializer.deserialize_map(MapVisitor(PhantomData))
}

struct MapVisitor<K, V>(PhantomData<(K, V)>);

impl<'de, K, V> Visitor<'de> for MapVisitor<K, V>
where
    K: From<u64> + Ord,
    V: Deserialize<'de>,
{
    type Value = BTreeMap<K, V>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map with number keys")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
        let mut map = BTreeMap::new();
        while let Some((NumberKey(key), value)) = access.next_entry::<NumberKey, V>()? {
            map.insert(K::from(key), value);
        }
        Ok(map)
    }
}

/// A map key: `2` or `"2"`.
struct NumberKey(u64);

impl<'de> Deserialize<'de> for NumberKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<NumberKey, D::Error> {
        deserializer.deserialize_any(NumberKeyVisitor)
    }
}

struct NumberKeyVisitor;

impl Visitor<'_> for NumberKeyVisitor {
    type Value = NumberKey;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a whole number, or a string holding one")
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<NumberKey, E> {
        Ok(NumberKey(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<NumberKey, E> {
        u64::try_from(value).map(NumberKey).map_err(|_| E::custom(format!("map key {value} is negative")))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<NumberKey, E> {
        value.trim().parse().map(NumberKey).map_err(|_| E::custom(format!("map key `{value}` is not a whole number")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Holder {
        #[serde(default, deserialize_with = "btree")]
        ids: BTreeMap<u64, u64>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(tag = "role")]
    enum Tagged {
        Main(Holder),
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(tag = "role")]
    enum TaggedPlain {
        Main(Plain),
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Plain {
        ids: BTreeMap<u64, u64>,
    }

    #[test]
    fn a_plain_number_map_fails_inside_a_tagged_enum() {
        // The bug this module exists for: serde's buffered value keeps the key a string.
        let text = serde_json::to_string(&TaggedPlain::Main(Plain { ids: BTreeMap::from([(2, 5)]) })).unwrap();
        let error = serde_json::from_str::<TaggedPlain>(&text).unwrap_err().to_string();
        assert!(error.contains("invalid type: string \"2\", expected u64"), "{error}");
    }

    #[test]
    fn number_keys_read_back_inside_a_tagged_enum_and_on_their_own() {
        let value = Tagged::Main(Holder { ids: BTreeMap::from([(2, 5), (10, 1)]) });
        let text = serde_json::to_string(&value).unwrap();
        assert_eq!(serde_json::from_str::<Tagged>(&text).unwrap(), value);
        let Tagged::Main(holder) = value;
        let text = serde_json::to_string(&holder).unwrap();
        assert_eq!(serde_json::from_str::<Holder>(&text).unwrap(), holder);
        assert_eq!(serde_json::from_value::<Holder>(serde_json::to_value(&holder).unwrap()).unwrap(), holder);
    }

    #[test]
    fn a_main_component_from_another_page_reads_back() {
        // The saved form that stopped `workspace.json` from opening (QA 2026-12-04).
        use crate::components::{ComponentRole, Linked, MainComponent};
        let linked = Linked { page: 3, source: 7, ids: BTreeMap::from([(2, 40), (7, 41)]) };
        let role = ComponentRole::Main(MainComponent { linked: Some(linked), ..MainComponent::default() });
        let text = serde_json::to_string_pretty(&role).unwrap();
        assert_eq!(serde_json::from_str::<ComponentRole>(&text).unwrap(), role);
    }

    #[test]
    fn a_key_that_is_not_a_number_is_refused() {
        assert!(serde_json::from_str::<Holder>(r#"{"ids": {"two": 5}}"#).is_err());
    }
}
