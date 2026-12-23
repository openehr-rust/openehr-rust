//! Encapsulated data: `DV_MULTIMEDIA` and `DV_PARSABLE`.
//!
//! These are the two data values whose content this crate does not understand:
//! a JPEG and an XML fragment. That makes them the two most dangerous, and the
//! module is built around that.
//!
//! # Bytes are not printed, ever
//!
//! A `DV_MULTIMEDIA` holds an image that may be a photograph of a patient.
//! Neither [`Display`](core::fmt::Display) nor [`Debug`](core::fmt::Debug)
//! renders the bytes here — `Debug` is hand-written to print the media type and
//! a length. This is the one place the crate overrides its usual rule that
//! `Debug` may show everything, because "everything" is a megabyte of base64
//! that will be pasted into a ticket.
//!
//! # Integrity checks are checked, not trusted
//!
//! `DV_MULTIMEDIA` carries `integrity_check` and `integrity_check_algorithm`.
//! A field saying "SHA-256: …" that nothing ever verifies is worse than no
//! field, because it reads as an assurance. [`DvMultimedia::verify_integrity`]
//! does the comparison, and reports *not checked* separately from *passed*.

use super::text::CodePhrase;
use super::uri::DvUri;
use crate::error::ParseError;
use core::fmt;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

/// Base64 is how canonical openEHR JSON carries `Array<Byte>`.
mod base64 {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    /// The capacity hint of "no pre-sizing": the string grows on demand.
    const NO_CAPACITY_HINT: usize = 0;

    pub fn encode(bytes: &[u8]) -> String {
        // Fallback: `NO_CAPACITY_HINT` — only a capacity hint, so a size that
        // does not fit `usize` just means the string is not pre-sized.
        let capacity = bytes
            .len()
            .div_ceil(3)
            .checked_mul(4)
            .unwrap_or(NO_CAPACITY_HINT);
        let mut out = String::with_capacity(capacity);
        for chunk in bytes.chunks(3) {
            // A chunk is 1 to 3 bytes; the missing ones are zero padding (RFC 4648 section 4).
            let first = chunk.first().copied().unwrap_or(0);
            let second = chunk.get(1).copied().unwrap_or(0);
            let third = chunk.get(2).copied().unwrap_or(0);
            // The four 6-bit groups of the 24 bits `first ++ second ++ third`.
            // RCA-BIT-2: bit-field work with constant shifts, no quantities.
            let groups = [
                first >> 2,
                ((first & 0x03) << 4) | (second >> 4),
                ((second & 0x0F) << 2) | (third >> 6),
                third & 0x3F,
            ];
            for (i, group) in groups.into_iter().enumerate() {
                if i <= chunk.len() {
                    // `group` is at most 0x3F = 63, so it indexes the 64-entry alphabet.
                    out.push(char::from(ALPHABET[usize::from(group)]));
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    pub fn decode(text: &str) -> Option<Vec<u8>> {
        let mut acc: u32 = 0;
        let mut bits = 0u32;
        let mut data_chars = 0usize;
        let mut pad_chars = 0usize;
        let mut out = Vec::with_capacity(text.len() / 4 * 3);
        for c in text.bytes() {
            // Whitespace inside base64 is common in XML-derived payloads and
            // carries no information; rejecting it would fail on data that
            // every other implementation reads.
            if c.is_ascii_whitespace() {
                continue;
            }
            if c == b'=' {
                pad_chars += 1;
                if pad_chars > 2 {
                    return None;
                }
                continue;
            }
            // No data symbol may appear after padding begins.
            if pad_chars > 0 {
                return None;
            }
            let v = u32::try_from(ALPHABET.iter().position(|a| *a == c)?).ok()?;
            data_chars += 1;
            acc = (acc << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                // The low byte of `acc >> bits`: the mask makes it at most 0xFF.
                out.push(u8::try_from((acc >> bits) & 0xFF).ok()?);
            }
        }
        // Reject a dangling 6-bit symbol, incomplete padded quanta, and
        // non-zero trailing pad bits (RFC 4648 §3.5).
        if data_chars % 4 == 1
            || (pad_chars > 0 && !(data_chars + pad_chars).is_multiple_of(4))
            // With no bits left over the mask is zero, so this needs no guard.
            || (acc & ((1 << bits) - 1)) != 0
        {
            return None;
        }
        Some(out)
    }
}

mod bytes_serde {
    use serde::{Deserialize, Deserializer, Serializer};

    // `&Option<Vec<u8>>` rather than `Option<&[u8]>`: this is the signature
    // serde's `#[serde(with = ...)]` calls, and it is not ours to choose.
    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(v: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(bytes) => s.serialize_str(&super::base64::encode(bytes)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        let raw = Option::<String>::deserialize(d)?;
        raw.map(|text| {
            super::base64::decode(&text).ok_or_else(|| serde::de::Error::custom("not valid base64"))
        })
        .transpose()
    }
}

/// The attributes every `DV_ENCAPSULATED` carries.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EncapsulatedAttrs {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    charset: Option<CodePhrase>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    language: Option<CodePhrase>,
}

impl EncapsulatedAttrs {
    /// The character set, if recorded.
    #[must_use]
    pub fn charset(&self) -> Option<&CodePhrase> {
        self.charset.as_ref()
    }

    /// The language, if recorded.
    #[must_use]
    pub fn language(&self) -> Option<&CodePhrase> {
        self.language.as_ref()
    }
}

/// Whether an integrity check could be performed, and whether it passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum IntegrityCheck {
    /// The digest matches the data.
    Passed,
    /// The digest does not match the data. This is a finding.
    Failed,
    /// No digest was recorded. Nothing was checked, and nothing is claimed.
    NotRecorded,
    /// The data is not inline — only a URI is present — so there is nothing
    /// here to hash.
    NoInlineData,
    /// A digest was recorded under an algorithm this crate does not implement.
    ///
    /// Deliberately not `Failed`. Reporting an unsupported algorithm as a
    /// tamper finding burns an incident response on a dependency gap.
    UnsupportedAlgorithm,
}

impl IntegrityCheck {
    /// Whether this outcome is a positive assurance.
    ///
    /// Only [`IntegrityCheck::Passed`] is. In particular
    /// [`IntegrityCheck::NotRecorded`] is not, which is the distinction the
    /// enum exists to force.
    #[must_use]
    pub fn is_verified(self) -> bool {
        self == Self::Passed
    }
}

/// Binary content: an image, a waveform, a scanned document.
///
/// ```
/// use openehr::rm::data_types::{CodePhrase, DvMultimedia, IntegrityCheck};
///
/// let png = DvMultimedia::inline(
///     CodePhrase::new("IANA_media-types", "image/png").unwrap(),
///     b"\x89PNG\r\n\x1a\n".to_vec(),
/// );
/// assert_eq!(png.verify_integrity(), IntegrityCheck::NotRecorded);
///
/// let sealed = png.clone().with_sha256_integrity();
/// assert_eq!(sealed.verify_integrity(), IntegrityCheck::Passed);
/// ```
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DvMultimedia {
    #[serde(flatten)]
    encapsulated: EncapsulatedAttrs,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    alternate_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    uri: Option<DvUri>,
    #[serde(skip_serializing_if = "Option::is_none", default, with = "bytes_serde")]
    data: Option<Vec<u8>>,
    media_type: CodePhrase,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    compression_algorithm: Option<CodePhrase>,
    #[serde(skip_serializing_if = "Option::is_none", default, with = "bytes_serde")]
    integrity_check: Option<Vec<u8>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    integrity_check_algorithm: Option<CodePhrase>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    thumbnail: Option<Box<DvMultimedia>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    size: Option<i64>,
}

// Omitting fields from Debug is the entire point of this impl, so the lint
// that checks for completeness is the wrong check here. The omitted fields are
// `data` (patient imagery), `thumbnail` (the same, smaller), and the
// encapsulated attributes, which are uninteresting rather than sensitive.
#[allow(clippy::missing_fields_in_debug)]
impl fmt::Debug for DvMultimedia {
    /// Prints shape, never content. See the module header.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DvMultimedia")
            .field("media_type", &self.media_type.code_string())
            .field("data_len", &self.data.as_ref().map(Vec::len))
            .field("uri", &self.uri.as_ref().map(DvUri::value))
            .field("has_integrity_check", &self.integrity_check.is_some())
            .finish()
    }
}

impl DvMultimedia {
    /// Builds a multimedia value holding its content inline.
    #[must_use]
    pub fn inline(media_type: CodePhrase, data: Vec<u8>) -> Self {
        Self {
            encapsulated: EncapsulatedAttrs::default(),
            alternate_text: None,
            uri: None,
            // `size` is `None` ("unknown") when the length does not fit an
            // `i64`; a maximum would state a size that is not the size (RCA-P-3).
            size: i64::try_from(data.len()).ok(),
            data: Some(data),
            media_type,
            compression_algorithm: None,
            integrity_check: None,
            integrity_check_algorithm: None,
            thumbnail: None,
        }
    }

    /// Builds a multimedia value that points at content held elsewhere.
    #[must_use]
    pub fn external(media_type: CodePhrase, uri: DvUri) -> Self {
        Self {
            encapsulated: EncapsulatedAttrs::default(),
            alternate_text: None,
            uri: Some(uri),
            data: None,
            media_type,
            compression_algorithm: None,
            integrity_check: None,
            integrity_check_algorithm: None,
            thumbnail: None,
            size: None,
        }
    }

    /// Records a text alternative, for accessibility and for readers that
    /// cannot render the media type.
    #[must_use]
    pub fn with_alternate_text(mut self, text: impl Into<String>) -> Self {
        self.alternate_text = Some(text.into());
        self
    }

    /// Computes and attaches a SHA-256 integrity check over the inline data.
    ///
    /// SHA-256 and not SHA-1, although openEHR's terminology lists both:
    /// SHA-1 collisions are published and a clinical record may be retained for
    /// decades. Reading an instance that names SHA-1 still works; this crate
    /// just will not create one.
    ///
    /// Does nothing if the value has no inline data — there is nothing to hash,
    /// and writing a digest of the empty string would be an assurance about
    /// content that is not here.
    #[must_use]
    pub fn with_sha256_integrity(mut self) -> Self {
        if let Some(data) = &self.data {
            let digest = sha2::Sha256::digest(data);
            self.integrity_check = Some(digest.to_vec());
            self.integrity_check_algorithm = CodePhrase::new(
                "openehr_integrity_check_algorithms",
                crate::terminology::integrity_check_algorithm::SHA_256,
            )
            .ok();
        }
        self
    }

    /// Verifies the recorded integrity check against the inline data.
    ///
    /// See [`IntegrityCheck`] for why "no digest" is a distinct outcome from
    /// "digest matched".
    #[must_use]
    pub fn verify_integrity(&self) -> IntegrityCheck {
        let Some(expected) = &self.integrity_check else {
            return IntegrityCheck::NotRecorded;
        };
        let Some(data) = &self.data else {
            return IntegrityCheck::NoInlineData;
        };
        // Without a declared algorithm, guessing SHA-256 would report a valid
        // SHA-512 or SHA-1 digest as `Failed` (a false tamper finding).
        let Some(algorithm) = self
            .integrity_check_algorithm
            .as_ref()
            .map(CodePhrase::code_string)
        else {
            return IntegrityCheck::UnsupportedAlgorithm;
        };
        let actual = match algorithm {
            "SHA-256" => sha2::Sha256::digest(data).to_vec(),
            "SHA-512" => sha2::Sha512::digest(data).to_vec(),
            _ => return IntegrityCheck::UnsupportedAlgorithm,
        };
        // Constant time is not required here: the digest is public, and the
        // data it covers is already in hand. `subtle` is reserved for the
        // audit chain, where the comparison is against a secret.
        if actual == *expected {
            IntegrityCheck::Passed
        } else {
            IntegrityCheck::Failed
        }
    }

    /// The attributes every `DV_ENCAPSULATED` carries — `charset` and
    /// `language`.
    ///
    /// Added by `lib:A-34`. Both were serialized, deserialized and preserved
    /// across a round trip, and **unreadable**: `EncapsulatedAttrs` is exported
    /// but nothing returned one, so a caller holding this value could not ask
    /// what character set or language it declared. Data kept and not reachable
    /// is data nobody can act on.
    #[must_use]
    pub fn encapsulated(&self) -> &EncapsulatedAttrs {
        &self.encapsulated
    }

    /// The media type.
    #[must_use]
    pub fn media_type(&self) -> &CodePhrase {
        &self.media_type
    }

    /// The inline content, if any.
    #[must_use]
    pub fn data(&self) -> Option<&[u8]> {
        self.data.as_deref()
    }

    /// The external location, if any.
    #[must_use]
    pub fn uri(&self) -> Option<&DvUri> {
        self.uri.as_ref()
    }

    /// The text alternative, if recorded.
    #[must_use]
    pub fn alternate_text(&self) -> Option<&str> {
        self.alternate_text.as_deref()
    }

    /// The thumbnail, if any.
    #[must_use]
    pub fn thumbnail(&self) -> Option<&DvMultimedia> {
        self.thumbnail.as_deref()
    }

    /// The compression algorithm, if the content is compressed.
    #[must_use]
    pub fn compression_algorithm(&self) -> Option<&CodePhrase> {
        self.compression_algorithm.as_ref()
    }

    /// The algorithm that produced [`DvMultimedia::integrity_check`].
    #[must_use]
    pub fn integrity_check_algorithm(&self) -> Option<&CodePhrase> {
        self.integrity_check_algorithm.as_ref()
    }

    /// The recorded integrity check, if one was supplied.
    ///
    /// A digest, not content — safe to return, unlike [`DvMultimedia::data`].
    #[must_use]
    pub fn integrity_check(&self) -> Option<&[u8]> {
        self.integrity_check.as_deref()
    }

    /// The recorded size in bytes, if any.
    #[must_use]
    pub fn size(&self) -> Option<i64> {
        self.size
    }

    /// Whether the value has content to render: inline data or a URI.
    ///
    /// openEHR's invariant is that at least one is present. A `DV_MULTIMEDIA`
    /// with neither is an empty box with a media type on it.
    #[must_use]
    pub fn has_content(&self) -> bool {
        self.data.is_some() || self.uri.is_some()
    }
}

/// Content in a formalism this crate does not parse: an ADL fragment, an XML
/// document, an HL7 v2 message.
///
/// ```
/// use openehr::rm::data_types::DvParsable;
///
/// let timing = DvParsable::new("R2/2026-07-31T09:00:00Z/PT12H", "ISO8601").unwrap();
/// assert_eq!(timing.formalism(), "ISO8601");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DvParsable {
    #[serde(flatten)]
    encapsulated: EncapsulatedAttrs,
    value: String,
    formalism: String,
}

impl DvParsable {
    /// Builds parsable content.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the value or the formalism is empty. An empty
    /// formalism is the worse of the two: it leaves content that nothing can
    /// decide how to read.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr::rm::data_types::DvParsable;
    ///
    /// let timing = DvParsable::new("R3/2024-05-17T08:00:00Z/PT8H", "ISO8601")?;
    /// assert_eq!(timing.formalism(), "ISO8601");
    /// assert!(DvParsable::new("", "ISO8601").is_err());
    /// // Content nothing can decide how to read.
    /// assert!(DvParsable::new("R3/2024-05-17T08:00:00Z/PT8H", "").is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(value: impl Into<String>, formalism: impl Into<String>) -> Result<Self, ParseError> {
        let value = value.into();
        let formalism = formalism.into();
        if value.is_empty() {
            return Err(ParseError::invariant("DV_PARSABLE", "Value_valid"));
        }
        if formalism.is_empty() {
            return Err(ParseError::invariant("DV_PARSABLE", "Formalism_valid"));
        }
        Ok(Self {
            encapsulated: EncapsulatedAttrs::default(),
            value,
            formalism,
        })
    }

    /// The attributes every `DV_ENCAPSULATED` carries — `charset` and
    /// `language`.
    ///
    /// Added by `lib:A-34`. Both were serialized, deserialized and preserved
    /// across a round trip, and **unreadable**: `EncapsulatedAttrs` is exported
    /// but nothing returned one, so a caller holding this value could not ask
    /// what character set or language it declared. Data kept and not reachable
    /// is data nobody can act on.
    #[must_use]
    pub fn encapsulated(&self) -> &EncapsulatedAttrs {
        &self.encapsulated
    }

    /// The content.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The formalism the content is written in.
    #[must_use]
    pub fn formalism(&self) -> &str {
        &self.formalism
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn media() -> CodePhrase {
        CodePhrase::new("IANA_media-types", "image/png").unwrap()
    }

    /// Padding is optional; only padding that is present has to be complete.
    #[test]
    fn base64_without_padding_is_accepted() {
        assert_eq!(base64::decode("YQ").unwrap(), b"a");
        assert_eq!(base64::decode("YWI").unwrap(), b"ab");
    }

    #[test]
    fn base64_round_trips_including_padding_lengths() {
        for len in 0..8usize {
            let bytes: Vec<u8> = (0..len)
                .map(|i| u8::try_from(i * 37 % 251).unwrap())
                .collect();
            let text = base64::encode(&bytes);
            assert_eq!(base64::decode(&text).unwrap(), bytes, "len {len}");
        }
        assert_eq!(
            base64::encode(b"any carnal pleasure."),
            "YW55IGNhcm5hbCBwbGVhc3VyZS4="
        );
        assert_eq!(
            base64::decode("YW55IGNhcm5hbCBwbGVhc3VyZS4=").unwrap(),
            b"any carnal pleasure."
        );
        assert_eq!(
            base64::decode("Y W55\nIGNhcm5hbA==").unwrap(),
            b"any carnal"
        );
        // Malformed padding, trailing garbage after `=`, dangling 6-bit
        // symbols, and non-zero pad bits must all be refused rather than
        // silently truncated.
        for malformed in [
            "SGVsbG8=GARBAGE",
            "====",
            "===",
            "A=",
            "A",
            "YQ=",
            "YR==",
            "SGVsbG8=!",
            // Data after padding whose totals and pad bits would otherwise pass.
            "==YQ",
        ] {
            assert_eq!(
                base64::decode(malformed),
                None,
                "accepted malformed base64 {malformed:?}"
            );
        }
    }

    #[test]
    fn external_multimedia_round_trips_without_inline_bytes_or_an_invented_digest() {
        let external =
            DvMultimedia::external(media(), DvUri::new("https://example.org/x.png").unwrap())
                .with_sha256_integrity();
        assert_eq!(external.verify_integrity(), IntegrityCheck::NotRecorded);
        let json = serde_json::to_string(&external).unwrap();
        assert!(!json.contains("\"data\""));
        let back: DvMultimedia = serde_json::from_str(&json).unwrap();
        assert_eq!(back, external);

        // `skip_serializing_if` normally bypasses this helper for `None`, but
        // serde's `with` contract still requires the helper to be total.
        let none: Option<Vec<u8>> = None;
        assert_eq!(
            bytes_serde::serialize(&none, serde_json::value::Serializer).unwrap(),
            serde_json::Value::Null
        );
    }

    #[test]
    fn integrity_outcomes_are_distinguished() {
        let bare = DvMultimedia::inline(media(), b"abc".to_vec());
        assert_eq!(bare.verify_integrity(), IntegrityCheck::NotRecorded);
        assert!(!bare.verify_integrity().is_verified());

        let sealed = bare.clone().with_sha256_integrity();
        assert_eq!(sealed.verify_integrity(), IntegrityCheck::Passed);

        let mut tampered = sealed.clone();
        tampered.data = Some(b"abd".to_vec());
        assert_eq!(tampered.verify_integrity(), IntegrityCheck::Failed);

        // A digest recorded against content that is not here: the digest
        // cannot be checked, and reporting that as a pass would be the exact
        // false assurance this enum exists to prevent.
        let mut external =
            DvMultimedia::external(media(), DvUri::new("https://example.org/x.png").unwrap());
        assert_eq!(external.verify_integrity(), IntegrityCheck::NotRecorded);
        external.integrity_check = Some(sha2::Sha256::digest(b"abc").to_vec());
        assert_eq!(external.verify_integrity(), IntegrityCheck::NoInlineData);
        assert!(!external.verify_integrity().is_verified());
    }

    #[test]
    fn debug_does_not_print_the_bytes() {
        let marker = b"ZZ-DISTINCTIVE-9999";
        let m = DvMultimedia::inline(media(), marker.to_vec());
        let rendered = format!("{m:?}");
        assert!(!rendered.contains("ZZ-DISTINCTIVE"), "{rendered}");
        assert!(rendered.contains("data_len"));
    }

    #[test]
    fn sha1_is_readable_but_not_writable() {
        // Reading an instance that names SHA-1 must not panic or mis-report.
        let mut m = DvMultimedia::inline(media(), b"abc".to_vec());
        m.integrity_check = Some(vec![0; 20]);
        m.integrity_check_algorithm =
            CodePhrase::new("openehr_integrity_check_algorithms", "SHA-1").ok();
        assert_eq!(m.verify_integrity(), IntegrityCheck::UnsupportedAlgorithm);

        // A recorded digest with no declared algorithm must not guess SHA-256
        // and falsely report `Failed`.
        let mut missing_alg = DvMultimedia::inline(media(), b"abc".to_vec());
        missing_alg.integrity_check = Some(sha2::Sha512::digest(b"abc").to_vec());
        assert_eq!(
            missing_alg.verify_integrity(),
            IntegrityCheck::UnsupportedAlgorithm
        );

        // And nothing this crate builds names it.
        let ours = DvMultimedia::inline(media(), b"abc".to_vec()).with_sha256_integrity();
        assert_eq!(
            ours.integrity_check_algorithm.unwrap().code_string(),
            "SHA-256"
        );
    }

    /// Every outcome `verify_integrity` can report, and both digest algorithms.
    ///
    /// `is_verified` could answer `false` always and the `SHA-512` arm could be
    /// deleted (`lib:A-09`). Both fail *safe* — an unverified reading and an
    /// `UnsupportedAlgorithm` are refusals, not false assurances — but the enum
    /// exists precisely to keep five different answers apart, and two of them
    /// collapsing into one is how "we never checked" starts reading like "we
    /// checked and it was fine" in the opposite direction.
    ///
    /// `lib:A-22` already found `Integrity_check_validity` reported for the
    /// wrong rule here. This is the check itself.
    #[test]
    fn every_integrity_outcome_is_distinguished_and_both_digests_verify() {
        let png = || CodePhrase::new("IANA_media-types", "image/png").unwrap();
        let data = b"\x89PNG\r\n\x1a\nclinical imagery".to_vec();

        // Passed: the digest this crate writes verifies against the data it
        // covers.
        let sealed = DvMultimedia::inline(png(), data.clone()).with_sha256_integrity();
        assert_eq!(sealed.verify_integrity(), IntegrityCheck::Passed);
        assert!(sealed.verify_integrity().is_verified());

        // NotRecorded: no digest at all. This is *not* a pass, which is the
        // distinction the enum exists to force.
        let unsealed = DvMultimedia::inline(png(), data.clone());
        assert_eq!(unsealed.verify_integrity(), IntegrityCheck::NotRecorded);
        assert!(
            !unsealed.verify_integrity().is_verified(),
            "an unchecked value was reported as verified"
        );

        // NoInlineData: a digest with nothing to check it against.
        let external =
            DvMultimedia::external(png(), DvUri::new("https://example.org/x.png").unwrap());
        assert_eq!(external.verify_integrity(), IntegrityCheck::NotRecorded);

        // The remaining outcomes need a digest this crate would not write, so
        // they arrive by deserialization — which is also the path a stored
        // record takes.
        let rebuilt = |algorithm: &str, digest: &[u8], with_data: bool| -> DvMultimedia {
            let mut o = serde_json::to_value(DvMultimedia::inline(png(), data.clone()))
                .expect("serialize")
                .as_object()
                .expect("an object")
                .clone();
            o.insert(
                "integrity_check".to_owned(),
                serde_json::Value::String(super::base64::encode(digest)),
            );
            o.insert(
                "integrity_check_algorithm".to_owned(),
                serde_json::to_value(
                    CodePhrase::new("openehr_integrity_check_algorithms", algorithm).unwrap(),
                )
                .expect("serialize"),
            );
            if !with_data {
                o.remove("data");
            }
            serde_json::from_value(serde_json::Value::Object(o)).expect("deserialize")
        };

        // SHA-512 verifies. Deleting its arm turns a genuine check into
        // `UnsupportedAlgorithm` — a refusal rather than a pass, but a record
        // that was verifiable is then reported as unverifiable forever.
        let sha512 = sha2::Sha512::digest(&data).to_vec();
        assert_eq!(
            rebuilt("SHA-512", &sha512, true).verify_integrity(),
            IntegrityCheck::Passed,
            "a SHA-512 integrity check did not verify"
        );

        // Failed: a digest that does not match. This is the tamper finding.
        let mut wrong = sha512.clone();
        wrong[0] ^= 0xFF;
        assert_eq!(
            rebuilt("SHA-512", &wrong, true).verify_integrity(),
            IntegrityCheck::Failed
        );
        assert!(
            !rebuilt("SHA-512", &wrong, true)
                .verify_integrity()
                .is_verified()
        );

        // NoInlineData: a digest, no data.
        assert_eq!(
            rebuilt("SHA-512", &sha512, false).verify_integrity(),
            IntegrityCheck::NoInlineData
        );

        // UnsupportedAlgorithm: named, understood to be a real algorithm, not
        // implemented here. Deliberately not `Failed` — reporting a dependency
        // gap as tampering burns an incident response.
        assert_eq!(
            rebuilt("SHA-1", &sha512, true).verify_integrity(),
            IntegrityCheck::UnsupportedAlgorithm
        );

        // Only `Passed` is a positive assurance, so no two outcomes may agree
        // with it.
        for outcome in [
            IntegrityCheck::NotRecorded,
            IntegrityCheck::NoInlineData,
            IntegrityCheck::Failed,
            IntegrityCheck::UnsupportedAlgorithm,
        ] {
            assert!(!outcome.is_verified(), "{outcome:?} claimed verification");
        }
        assert!(IntegrityCheck::Passed.is_verified());
    }

    /// The inline payload and the encapsulated attributes are reported as
    /// recorded.
    ///
    /// `data` could answer `None`, an empty slice, or a single zero byte for
    /// every value (`lib:A-09`) — and `verify_integrity` reads the same field,
    /// so a lying accessor and a passing digest are not the same guarantee.
    /// `charset` and `language` are the two attributes `DV_ENCAPSULATED`'s
    /// unenforced invariants concern (`L10.11`), so what they report is what a
    /// reader has to go on.
    #[test]
    fn the_payload_and_encapsulated_attributes_are_reported() {
        let png = CodePhrase::new("IANA_media-types", "image/png").unwrap();
        let data = b"\x89PNG\r\n\x1a\n".to_vec();

        let inline = DvMultimedia::inline(png.clone(), data.clone());
        assert_eq!(inline.data(), Some(&data[..]));
        assert_eq!(inline.uri(), None);
        assert_eq!(inline.media_type(), &png);

        let external = DvMultimedia::external(
            png.clone(),
            DvUri::new("https://example.org/x.png").unwrap(),
        );
        assert_eq!(external.data(), None, "an external value has no payload");
        assert!(external.uri().is_some());

        // Two different payloads must read back differently — a constant
        // accessor makes every image the same image.
        let other = DvMultimedia::inline(png, b"GIF89a".to_vec());
        assert_ne!(inline.data(), other.data());

        // Alternate text and thumbnail: absent unless recorded, and reported
        // as given otherwise. A thumbnail is itself a DV_MULTIMEDIA — smaller,
        // but still the same duty to not lie about its own content.
        let png2 = CodePhrase::new("IANA_media-types", "image/png").unwrap();
        assert_eq!(
            DvMultimedia::inline(png2.clone(), data.clone()).alternate_text(),
            None
        );
        let captioned = DvMultimedia::inline(png2.clone(), data.clone())
            .with_alternate_text("chest X-ray, PA view");
        assert_eq!(captioned.alternate_text(), Some("chest X-ray, PA view"));

        // `thumbnail` has no builder; deserialization is the only path.
        let thumb = DvMultimedia::inline(png2.clone(), b"thumb-bytes".to_vec());
        let mut object = serde_json::to_value(DvMultimedia::inline(png2, data))
            .expect("serialize")
            .as_object()
            .expect("an object")
            .clone();
        object.insert(
            "thumbnail".to_owned(),
            serde_json::to_value(&thumb).expect("serialize"),
        );
        let with_thumb: DvMultimedia =
            serde_json::from_value(serde_json::Value::Object(object)).expect("deserialize");
        assert!(
            with_thumb.thumbnail().is_some(),
            "a recorded thumbnail was dropped"
        );
        assert_eq!(
            with_thumb.thumbnail().and_then(DvMultimedia::data),
            Some(&b"thumb-bytes"[..])
        );

        // The encapsulated attributes: absent unless recorded, and reported as
        // given when they are. They arrive by deserialization.
        let bare: DvParsable = DvParsable::new("x", "ISO8601").unwrap();
        assert_eq!(bare.encapsulated().charset(), None);
        assert_eq!(bare.encapsulated().language(), None);

        // DV_MULTIMEDIA carries the same attrs through its own accessor —
        // a distinct field from DV_PARSABLE's, and `EncapsulatedAttrs` is
        // `#[derive(Default)]`, so asserting only the absent case here cannot
        // tell a real accessor from one replaced with a leaked default (both
        // report `None`). It has to be checked populated.
        let plain_media = DvMultimedia::inline(
            CodePhrase::new("IANA_media-types", "image/png").unwrap(),
            b"x".to_vec(),
        );
        assert_eq!(plain_media.encapsulated().charset(), None);

        let mut object = serde_json::to_value(&plain_media)
            .expect("serialize")
            .as_object()
            .expect("an object")
            .clone();
        object.insert(
            "charset".to_owned(),
            serde_json::to_value(CodePhrase::new("IANA_character-sets", "UTF-8").unwrap())
                .expect("serialize"),
        );
        let charset_set: DvMultimedia =
            serde_json::from_value(serde_json::Value::Object(object)).expect("deserialize");
        assert_eq!(
            charset_set
                .encapsulated()
                .charset()
                .map(CodePhrase::code_string),
            Some("UTF-8"),
            "a recorded charset was dropped by DvMultimedia::encapsulated"
        );

        let annotated: DvParsable = serde_json::from_str(
            r#"{"value":"x","formalism":"ISO8601",
                "charset":{"terminology_id":{"value":"IANA_character-sets"},"code_string":"UTF-8"},
                "language":{"terminology_id":{"value":"ISO_639-1"},"code_string":"en"}}"#,
        )
        .expect("deserialize");
        assert_eq!(
            annotated
                .encapsulated()
                .charset()
                .map(CodePhrase::code_string),
            Some("UTF-8")
        );
        assert_eq!(
            annotated
                .encapsulated()
                .language()
                .map(CodePhrase::code_string),
            Some("en")
        );

        let bad_base64 = serde_json::from_str::<DvMultimedia>(
            r#"{"_type":"DV_MULTIMEDIA","media_type":{"terminology_id":{"value":"IANA_media-types"},"code_string":"image/png"},"data":"!!!","size":3}"#,
        )
        .unwrap_err();
        assert!(
            bad_base64.to_string().contains("not valid base64"),
            "{bad_base64}"
        );
    }
}
