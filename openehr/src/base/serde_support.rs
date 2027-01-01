//! Serde glue for the identifier types.
//!
//! openEHR identifiers have two JSON shapes, and which one applies depends on
//! where the identifier sits:
//!
//! | Shape | Where | Example |
//! | --- | --- | --- |
//! | bare string | inside another identifier's `value` | `"87284370-…::ehr1.nhs.uk::2"` |
//! | typed object | as an RM attribute | `{"_type":"HIER_OBJECT_ID","value":"…"}` |
//!
//! Two macros, therefore. Both are `#[doc(hidden)]` implementation details.
//!
//! # Reading is lenient, writing is canonical
//!
//! [`crate::impl_valued_serde`] **accepts** a bare string where an object is
//! expected.
//! Real openEHR payloads do this constantly — `{"terminology_id": "SNOMED-CT"}`
//! appears in template tooling output, and rejecting it converts a cosmetic
//! divergence into an import failure. It always **writes** the typed object,
//! so nothing this crate emits inherits the leniency, and a round trip
//! normalises rather than propagating.
//!
//! The `_type` on input is checked when present and defaulted when absent: a
//! `_type` naming a *different* class is a genuine error, because the caller
//! believes the value is something it is not.

use std::collections::BTreeMap;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

/// The key under which `serde_json`'s `arbitrary_precision` hands a number to a
/// visitor. Pinned by `free_form_content_keeps_every_digit`.
const NUMBER_TOKEN: &str = "$serde_json::private::Number";

/// Keeps the first value of a member, and refuses the second (`J9.16`).
pub(crate) fn set_once<T, E: Error>(
    slot: &mut Option<T>,
    value: T,
    member: &'static str,
) -> Result<(), E> {
    match slot.replace(value) {
        Some(_) => Err(E::duplicate_field(member)),
        None => Ok(()),
    }
}

/// The refusal for a repeated key whose name the sender chose: it is not quoted
/// back (`X11.7`).
fn repeated_key<E: Error>() -> E {
    E::custom("an object names the same member twice")
}

/// A map that refuses a repeated key, where the standard maps keep the last.
pub(crate) struct UniqueMap<V>(pub(crate) BTreeMap<String, V>);

impl<'de, V: Deserialize<'de>> Deserialize<'de> for UniqueMap<V> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Entries<V>(core::marker::PhantomData<V>);

        impl<'de, V: Deserialize<'de>> Visitor<'de> for Entries<V> {
            type Value = UniqueMap<V>;

            fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = BTreeMap::new();
                while let Some((key, value)) = map.next_entry::<String, V>()? {
                    if entries.insert(key, value).is_some() {
                        return Err(repeated_key());
                    }
                }
                Ok(UniqueMap(entries))
            }
        }

        d.deserialize_map(Entries(core::marker::PhantomData))
    }
}

/// `deserialize_with` for a map attribute.
pub(crate) fn unique_map<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<String, V>, D::Error> {
    UniqueMap::deserialize(d).map(|m| m.0)
}

/// `deserialize_with` for a map of maps.
pub(crate) fn unique_nested_map<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<String, BTreeMap<String, V>>, D::Error> {
    let outer = UniqueMap::<UniqueMap<V>>::deserialize(d)?.0;
    Ok(outer.into_iter().map(|(k, v)| (k, v.0)).collect())
}

/// Free-form JSON with no repeated key at any depth. `serde_json::Value` keeps
/// the last.
struct UniqueValue(Value);

impl<'de> Deserialize<'de> for UniqueValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Any;

        impl<'de> Visitor<'de> for Any {
            type Value = UniqueValue;

            fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str("a JSON value")
            }

            fn visit_unit<E: Error>(self) -> Result<UniqueValue, E> {
                Ok(UniqueValue(Value::Null))
            }

            fn visit_bool<E: Error>(self, v: bool) -> Result<UniqueValue, E> {
                Ok(UniqueValue(v.into()))
            }

            fn visit_i64<E: Error>(self, v: i64) -> Result<UniqueValue, E> {
                Ok(UniqueValue(v.into()))
            }

            fn visit_u64<E: Error>(self, v: u64) -> Result<UniqueValue, E> {
                Ok(UniqueValue(v.into()))
            }

            fn visit_f64<E: Error>(self, v: f64) -> Result<UniqueValue, E> {
                Ok(UniqueValue(v.into()))
            }

            fn visit_str<E: Error>(self, v: &str) -> Result<UniqueValue, E> {
                Ok(UniqueValue(v.into()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<UniqueValue, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<UniqueValue>()? {
                    items.push(item.0);
                }
                Ok(UniqueValue(Value::Array(items)))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<UniqueValue, A::Error> {
                let mut object = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if object.is_empty() && key == NUMBER_TOKEN {
                        let digits: String = map.next_value()?;
                        let number = digits.parse().map_err(A::Error::custom)?;
                        return Ok(UniqueValue(Value::Number(number)));
                    }
                    let value = map.next_value::<UniqueValue>()?.0;
                    if object.insert(key, value).is_some() {
                        return Err(repeated_key());
                    }
                }
                Ok(UniqueValue(Value::Object(object)))
            }
        }

        d.deserialize_any(Any)
    }
}

/// `deserialize_with` for free-form content: an object, unique at every depth,
/// in the order it arrived.
pub(crate) fn unique_object<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<serde_json::Map<String, Value>, D::Error> {
    match UniqueValue::deserialize(d)?.0 {
        Value::Object(object) => Ok(object),
        _ => Err(D::Error::custom("expected an object")),
    }
}

// A class may be declared where a subclass of it is legal: `ReferenceRange.meaning`
// is a `DV_TEXT` and a document may hold a `DV_CODED_TEXT` there. This crate
// types such a slot as the parent, which has nowhere to keep what the subclass
// adds, and `J9.9` lets a reader ignore a member it does not know, so the code
// of a coded meaning was read and thrown away (`A-202`). Each marker below is a
// member the parent must not be given. It is refused by name and never quoted.
macro_rules! refused_member {
    ($name:ident, $message:literal) => {
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
        pub(crate) struct $name;

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                // `null` is the same as absent, as everywhere else.
                match Option::<::serde::de::IgnoredAny>::deserialize(d)? {
                    None => Ok(Self),
                    Some(_) => Err(::serde::de::Error::custom($message)),
                }
            }
        }
    };
}

refused_member!(
    NoCode,
    "defining_code is given where only a DV_TEXT can be held, so a DV_CODED_TEXT would lose its code"
);
refused_member!(
    NoRelationship,
    "relationship is given where only a PARTY_IDENTIFIED can be held, so a PARTY_RELATED would lose it"
);
refused_member!(
    NoAttestation,
    "a member of ATTESTATION is given where only an AUDIT_DETAILS can be held, so it would be lost"
);
refused_member!(
    NoPath,
    "path is given where only an OBJECT_REF can be held, so a LOCATABLE_REF would lose it"
);

/// Serialize/deserialize a type as a bare JSON string via `Display`/`FromStr`.
#[doc(hidden)]
#[macro_export]
macro_rules! impl_string_serde {
    ($ty:ty, $name:expr) => {
        impl ::serde::Serialize for $ty {
            fn serialize<S: ::serde::Serializer>(
                &self,
                s: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $ty {
            fn deserialize<D: ::serde::Deserializer<'de>>(
                d: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let raw = <::std::string::String as ::serde::Deserialize>::deserialize(d)?;
                raw.parse().map_err(|e: $crate::ParseError| {
                    ::serde::de::Error::custom(format!("{}: {}", $name, e.reason))
                })
            }
        }
    };
}

/// Serialize/deserialize an `OBJECT_ID` descendant as `{"_type": …, "value": …}`.
///
/// Extra keys carried by the sender are ignored rather than rejected: openEHR
/// adds attributes to identifier classes between minor releases (`OBJECT_REF`
/// gained `namespace`), and a strict reader rejects tomorrow's payload for
/// containing something it does not need.
#[doc(hidden)]
#[macro_export]
macro_rules! impl_valued_serde {
    ($ty:ty, $name:literal) => {
        impl ::serde::Serialize for $ty {
            fn serialize<S: ::serde::Serializer>(
                &self,
                s: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                use ::serde::ser::SerializeStruct as _;
                let mut st = s.serialize_struct($name, 2)?;
                st.serialize_field("_type", $name)?;
                st.serialize_field("value", &self.to_string())?;
                st.end()
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $ty {
            fn deserialize<D: ::serde::Deserializer<'de>>(
                d: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let raw = $crate::base::serde_support::ValuedId::deserialize_checked(d, $name)?;
                raw.parse().map_err(|e: $crate::ParseError| {
                    ::serde::de::Error::custom(format!("{}: {}", $name, e.reason))
                })
            }
        }
    };
}

/// The permissive input form behind [`crate::impl_valued_serde`].
#[doc(hidden)]
pub struct ValuedId;

impl ValuedId {
    /// Reads either `"text"` or `{"_type": …, "value": "text"}` and returns the
    /// `value`.
    ///
    /// # Errors
    ///
    /// Fails if the input is neither shape, if `value` is missing, or if a
    /// present `_type` names a different class.
    #[doc(hidden)]
    pub fn deserialize_checked<'de, D: serde::Deserializer<'de>>(
        d: D,
        expected: &'static str,
    ) -> Result<String, D::Error> {
        struct V(&'static str);

        impl<'de> Visitor<'de> for V {
            type Value = String;

            fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "a string or a {{\"value\": …}} object for {}", self.0)
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<String, E> {
                Ok(v.to_owned())
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<String, A::Error> {
                let mut value: Option<String> = None;
                let mut declared: Option<()> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "value" => set_once(&mut value, map.next_value()?, "value")?,
                        "_type" => {
                            set_once(&mut declared, (), "_type")?;
                            let ty: String = map.next_value()?;
                            // A generic id declared as something else is a
                            // caller error, not a formatting quirk: silently
                            // reinterpreting it would hand back an identifier
                            // of a class the sender did not mean.
                            if ty != self.0 {
                                return Err(A::Error::custom(format!(
                                    "expected {} for _type",
                                    self.0
                                )));
                            }
                        }
                        _ => {
                            map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                value.ok_or_else(|| A::Error::missing_field("value"))
            }
        }

        d.deserialize_any(V(expected))
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use crate::base::{GenericId, HierObjectId, ObjectId, TemplateId, Uid, UidBasedId};
    use crate::security::access::{AccessControlSettings, OpaqueSettings};

    #[test]
    fn an_identifier_type_error_does_not_echo_the_supplied_tag() {
        let input = r#"{"_type":"MARKER","value":"a"}"#;
        for error in [
            serde_json::from_str::<TemplateId>(input).unwrap_err(),
            serde_json::from_str::<UidBasedId>(input).unwrap_err(),
            serde_json::from_str::<ObjectId>(input).unwrap_err(),
        ] {
            assert!(error.to_string().contains("_type"), "{error}");
            assert!(!error.to_string().contains("MARKER"), "{error}");
        }
    }

    /// `J9.16`, for the three hand-written identifier readers. Each of these was
    /// accepted, keeping the last (`A-100`).
    #[test]
    fn an_identifier_naming_a_member_twice_is_refused() {
        fn refused<T: serde::de::DeserializeOwned + core::fmt::Debug>(json: &str) {
            let error = serde_json::from_str::<T>(json).unwrap_err().to_string();
            assert!(error.contains("duplicate field"), "{json}: {error}");
        }
        let uid = "87284370-2d4b-4e3d-a3f3-f303d2f4f34b";
        refused::<HierObjectId>(&format!(r#"{{"value":"{uid}","value":"{uid}"}}"#));
        refused::<TemplateId>(r#"{"_type":"TEMPLATE_ID","_type":"TEMPLATE_ID","value":"a"}"#);
        refused::<ObjectId>(r#"{"_type":"GENERIC_ID","scheme":"nhs","value":"A","value":"B"}"#);
        refused::<ObjectId>(r#"{"_type":"GENERIC_ID","scheme":"a","scheme":"b","value":"A"}"#);
        refused::<ObjectId>(r#"{"_type":"HIER_OBJECT_ID","_type":"GENERIC_ID","value":"A"}"#);
        refused::<UidBasedId>(r#"{"value":"a::b::1","value":"c::d::2"}"#);
        refused::<UidBasedId>(
            r#"{"_type":"OBJECT_VERSION_ID","_type":"HIER_OBJECT_ID","value":"a"}"#,
        );
        // `J9.9`: what is not read is not policed.
        serde_json::from_str::<TemplateId>(r#"{"x":1,"x":2,"value":"a"}"#).unwrap();
        serde_json::from_str::<GenericId>(r#"{"value":"A","scheme":"nhs"}"#).unwrap();
    }

    #[test]
    fn access_settings_naming_a_member_twice_are_refused() {
        for json in [
            r#"{"read_groups":["a"],"read_groups":["everyone"]}"#,
            r#"{"scheme":"x","scheme":"y"}"#,
            r#"{"scheme":"nl","rule":{"allow":false,"allow":true}}"#,
            r#"{"scheme":"nl","rules":[{"allow":false,"allow":true}]}"#,
        ] {
            let error = serde_json::from_str::<AccessControlSettings>(json)
                .unwrap_err()
                .to_string();
            assert!(error.contains("same member twice"), "{json}: {error}");
        }
        let direct = serde_json::from_str::<OpaqueSettings>(r#"{"scheme":"nl","a":1,"a":2}"#);
        assert!(direct.is_err(), "{direct:?}");
    }

    #[test]
    fn free_form_content_keeps_every_digit() {
        let json =
            r#"{"scheme":"nl","z":1.10,"a":[null,true,"s",123456789012345678901234567890,-1]}"#;
        let settings: AccessControlSettings = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&settings).unwrap(), json);
    }

    #[test]
    fn free_form_content_reads_from_a_format_with_native_numbers() {
        use serde::de::value::{BoolDeserializer, Error, F64Deserializer, I64Deserializer};
        use serde::de::value::{U64Deserializer, UnitDeserializer};
        use serde::de::{Deserialize, IntoDeserializer};
        let read = |r: Result<super::UniqueValue, Error>| r.unwrap().0;
        assert_eq!(read(Deserialize::deserialize(I64Deserializer::new(-1))), -1);
        assert_eq!(read(Deserialize::deserialize(U64Deserializer::new(1))), 1);
        assert_eq!(
            read(Deserialize::deserialize(F64Deserializer::new(0.5))),
            0.5
        );
        assert_eq!(
            read(Deserialize::deserialize(BoolDeserializer::new(true))),
            true
        );
        assert!(read(Deserialize::deserialize(UnitDeserializer::new())).is_null());
        // Bytes have no JSON form, so the refusal says what was expected.
        let bytes = super::UniqueValue::deserialize(
            serde::de::value::BytesDeserializer::<Error>::new(b"x"),
        );
        let refusal = bytes.err().unwrap().to_string();
        assert!(refusal.contains("expected a JSON value"), "{refusal}");
        let not_an_object: Result<_, Error> = super::unique_object("a".into_deserializer());
        assert!(not_an_object.is_err());
    }

    #[test]
    fn a_repeated_map_key_is_refused_at_either_level() {
        use std::collections::BTreeMap;
        let flat = |s| super::unique_map::<_, u8>(&mut serde_json::Deserializer::from_str(s));
        let nested =
            |s| super::unique_nested_map::<_, u8>(&mut serde_json::Deserializer::from_str(s));
        assert_eq!(
            flat(r#"{"a":1}"#).unwrap(),
            BTreeMap::from([("a".to_owned(), 1)])
        );
        assert!(flat(r#"{"a":1,"a":2}"#).is_err());
        let wrong = flat("3").unwrap_err().to_string();
        assert!(wrong.contains("expected an object"), "{wrong}");
        assert_eq!(nested(r#"{"en":{"a":1}}"#).unwrap()["en"]["a"], 1);
        assert!(nested(r#"{"en":{},"en":{}}"#).is_err());
        assert!(nested(r#"{"en":{"a":1,"a":2}}"#).is_err());
    }

    #[test]
    fn malformed_string_and_valued_identifiers_keep_their_class_in_the_error() {
        let string_error = serde_json::from_str::<Uid>(r#""not a uid!""#).unwrap_err();
        assert!(string_error.to_string().contains("UID"), "{string_error}");

        let valued_error = serde_json::from_str::<TemplateId>(r#"{"value":""}"#).unwrap_err();
        assert!(
            valued_error.to_string().contains("TEMPLATE_ID"),
            "{valued_error}"
        );
    }

    #[test]
    fn valued_identifiers_ignore_extensions_and_reject_the_wrong_json_shape() {
        let id: TemplateId =
            serde_json::from_str(r#"{"extension":{"future":true},"value":"ward-round"}"#).unwrap();
        assert_eq!(id.as_str(), "ward-round");

        let error = serde_json::from_str::<TemplateId>("42").unwrap_err();
        assert!(error.to_string().contains("a string or a"), "{error}");

        let missing = serde_json::from_str::<TemplateId>(r#"{"_type":"TEMPLATE_ID"}"#).unwrap_err();
        assert!(missing.to_string().contains("value"), "{missing}");
    }
}
