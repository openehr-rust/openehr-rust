//! Verifying the caller's assertion, with PASETO v4 public tokens.
//!
//! # This is not authentication, and the distinction is the whole design
//!
//! Authenticating means establishing an identity from a credential — a
//! password, a client certificate, a passkey — which needs a
//! credential store, a registration path, and a recovery path. This service has
//! none of those and MUST NOT acquire them (`db:S1.8`).
//!
//! What happens here is narrower and worth naming precisely: an issuer that
//! *did* authenticate somebody signs a statement saying who they are, and this
//! service checks the signature. The service is a **relying party**, never an
//! identity provider (`db:PR12.13`).
//!
//! The practical consequence is that `db:PR12.8` still holds. A deployment that
//! points [`KEYS_VAR`] at a key belonging to a careless issuer gets careless
//! attributions, and nothing here can tell.
//!
//! # Why PASETO rather than JWT
//!
//! JWT negotiates its algorithm in the token, and the token is supplied by the
//! attacker. That single design choice is the root of `alg: none`, of RS256
//! verified as HS256 against the public key as an HMAC secret, and of a decade
//! of library advisories that are all the same advisory.
//!
//! PASETO removes the negotiation: the version *is* the algorithm. `v4.public`
//! means Ed25519, and there is no field in which a caller can propose
//! otherwise. A verifier built for `v4.public` cannot be talked into doing
//! something else, because there is nothing to talk to (`db:PR12.14`).
//!
//! # Verify-only, which matters more here than in an ordinary service
//!
//! This crate holds a **public** key and no secret key, and there is no code
//! path in it that signs. That is not tidiness.
//!
//! A verified subject is destined for `AUDIT_DETAILS.committer`, which lands in
//! an append-only, hash-chained history whose entire purpose is to be evidence
//! later (`db:M3.16`, `db:M3.17`). Symmetric verification — PASETO `v4.local`,
//! or JWT's HS256 — would mean this service holds the key that *mints* tokens,
//! and an attacker who reached it could fabricate an attribution for a
//! clinician who never touched the system. That forgery would then be chained,
//! append-only, and indistinguishable from evidence.
//!
//! With `v4.public`, the worst a compromised instance can do is misuse the
//! tokens presented to it. Bad, and bounded (`db:PR12.15`).
//!
//! # PASETO replaces the header
//!
//! The principal comes from the token and from nothing else. No header names a
//! caller here: not `X-Principal`, not `X-Forwarded-User`, not
//! `X-On-Behalf-Of`, not `Remote-User`, not `X-Provenance`. There is no
//! trusted-proxy mode and no allow-listed-peer mode (`db:PR12.21`).
//!
//! The difference between the two designs is *where the check lives*. A
//! trusted header is believed because of where it arrived from, which puts the
//! check in the network diagram — and network diagrams are edited by people who
//! are not reading this. A header that is safe behind one ingress becomes
//! attacker-controlled the day a second route to the service exists, and
//! nothing in the code changes to mark that day. A signature is checked here,
//! on every request, and does not depend on any claim about topology still
//! being true.
//!
//! [`principal_from_headers`] reads exactly one header, and
//! `a_spoofed_identity_header_neither_authenticates_nor_overrides` holds it to
//! that. The prohibition is otherwise satisfied by nobody having written the
//! feature yet, which is a different thing.
//!
//! # What it deliberately does not do
//!
//! **Verification is not authorization.** Knowing that a caller is
//! `clinician-4417` says nothing on its own about which records they may open;
//! that policy is supplied by the issuer in the token's `openehr_grants` claim
//! and enforced per route by [`crate::authz`] (`db:PR12.18`), while write
//! routes also bind commit attribution to `principal.subject` (`db:PR12.19`).
//!
//! This module verifies the token and extracts [`Principal`]; access decisions
//! live in [`crate::authz`].

use std::sync::Arc;

use axa::AppContext;
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use pasetors::{
    Public,
    claims::{Claims, ClaimsValidationRules},
    errors::{ClaimValidationError, Error as PasetoError},
    keys::AsymmetricPublicKey,
    token::UntrustedToken,
    version4::{PublicToken, V4},
};

/// Environment variable holding the verification keys.
///
/// One or more PASERK `k4.public.…` strings, comma separated. More than one is
/// the rotation story: publish the incoming key alongside the outgoing one,
/// wait for every issued token to expire, then drop the old entry.
pub const KEYS_VAR: &str = "OPENEHR_PASETO_PUBLIC_KEYS";

/// Environment variable naming the expected `iss` claim. Optional.
pub const ISSUER_VAR: &str = "OPENEHR_PASETO_ISSUER";

/// Environment variable naming the expected `aud` claim. Optional, and see
/// [`PasetoVerifier::new`] for why leaving it unset is a real exposure.
pub const AUDIENCE_VAR: &str = "OPENEHR_PASETO_AUDIENCE";

/// Environment variable holding the implicit assertion. Optional.
///
/// PASETO v4 binds this into the signature without carrying it in the token, so
/// issuer and verifier must agree on it out of band. A deployment can use it to
/// tie tokens to one environment, which stops a staging token from being
/// replayed at production even when both trust the same issuer.
pub const IMPLICIT_VAR: &str = "OPENEHR_PASETO_IMPLICIT_ASSERTION";

/// The verifier, shared across requests.
pub type SharedVerifier = Arc<PasetoVerifier>;

/// The service could not be configured to verify anything.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConfigError {
    /// No verification key was supplied.
    ///
    /// Fatal rather than a warning, and fatal rather than falling back to
    /// serving unauthenticated traffic (`db:PR12.16`). A service that starts
    /// wide open when its configuration is incomplete fails in the direction
    /// where nothing looks wrong: the health check is green, requests succeed,
    /// and the only symptom is that anybody on the network can read the
    /// records.
    #[error(
        "{KEYS_VAR} is not set; this service verifies every request and refuses \
         to start without a verification key (see spec/databases/12-trust-principal-and-audit.md PR12.16)"
    )]
    NoKeys,

    /// A setting is present but cannot be read (`db:PR12.24`). The message
    /// names the setting and never quotes its value.
    #[error("{0}")]
    Setting(String),

    /// One entry was not a PASERK `k4.public.…` key.
    ///
    /// Names the position and not the value: a misconfigured variable is
    /// exactly the kind of thing that gets pasted into an issue.
    #[error("{KEYS_VAR} entry {index} is not a PASERK k4.public key")]
    BadKey {
        /// Zero-based position within the comma-separated list.
        index: usize,
    },
}

/// Why a request was refused.
///
/// Deliberately coarse. The variants a caller can act on are distinguished, and
/// the rest collapse into one answer so that trying tokens against this service
/// teaches an attacker nothing about which part failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Denial {
    /// No `Authorization` header.
    Missing,
    /// The header was not `Bearer <token>`, or the token was not `v4.public`.
    Malformed,
    /// The signature verified and the token has expired.
    ///
    /// Reported distinctly because it is the one failure with an obvious remedy
    /// — refresh and retry — and because it leaks nothing: pasetors checks the
    /// signature *before* the claims, so only the holder of an already-valid
    /// token can ever see this.
    Expired,
    /// The token did not verify, or its claims were refused.
    Invalid,
    /// The token verified and names nobody.
    ///
    /// A `sub` claim is required. pasetors validates registered claims but not
    /// their presence beyond `iat`/`nbf`/`exp`, so this is checked here. A
    /// token naming nobody cannot become an `AUDIT_DETAILS.committer`, and
    /// accepting one would mean the service knew, at the moment it wrote the
    /// row, that the attribution was empty.
    NoSubject,
    /// The verifier is not installed — the service has not finished starting.
    NotReady,
}

impl Denial {
    /// The `error_description` shown to the caller, and nothing more.
    const fn describe(self) -> &'static str {
        match self {
            Self::Missing => "an Authorization: Bearer <PASETO v4.public token> header is required",
            Self::Malformed => "expected Authorization: Bearer <PASETO v4.public token>",
            Self::Expired => "the token has expired",
            Self::Invalid | Self::NoSubject => "the token could not be verified",
            Self::NotReady => "the service is still starting",
        }
    }
}

impl IntoResponse for Denial {
    fn into_response(self) -> Response {
        if self == Self::NotReady {
            // Not the caller's fault and not fixable by re-presenting anything,
            // so not a 401. Same reasoning as the missing store in
            // `crate::controllers::store`.
            return (StatusCode::SERVICE_UNAVAILABLE, Self::NotReady.describe()).into_response();
        }
        // RFC 6750 §3: a request carrying no credentials gets a bare challenge;
        // one carrying bad credentials gets `error="invalid_token"`.
        let challenge = if self == Self::Missing {
            "Bearer".to_owned()
        } else {
            format!(
                "Bearer error=\"invalid_token\", error_description=\"{}\"",
                self.describe()
            )
        };
        // A challenge that is not a valid header value makes this a 500, never a
        // 401 without its challenge, which RFC 9110 §15.5.2 does not allow.
        let headers = [(header::WWW_AUTHENTICATE, challenge)];
        (StatusCode::UNAUTHORIZED, headers, self.describe()).into_response()
    }
}

/// Who the issuer says is calling.
///
/// Everything here is an assertion by the issuer, restated. This service
/// established none of it and MUST NOT present it as though it had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    /// The `sub` claim. Required.
    pub subject: String,
    /// An optional `name` claim, which maps onto `PARTY_IDENTIFIED.name`.
    pub name: Option<String>,
    /// The `iss` claim, if the token carried one.
    pub issuer: Option<String>,
    /// The `jti` claim, if the token carried one.
    pub token_id: Option<String>,
    /// The issuer's grants (`openehr_grants`, `db:PR12.18`): the only thing
    /// an access decision is made from. Empty when the token carries none,
    /// which allows no clinical request.
    pub grants: crate::authz::Grants,
    /// Whether the token permits adding a template (`db:PR12.28`).
    pub may_add_templates: bool,
}

/// Checks PASETO v4 public tokens against a set of configured public keys.
#[derive(Debug)]
pub struct PasetoVerifier {
    keys: Vec<AsymmetricPublicKey<V4>>,
    rules: ClaimsValidationRules,
    implicit: Option<Vec<u8>>,
}

impl PasetoVerifier {
    /// Builds a verifier from the environment.
    ///
    /// # Errors
    ///
    /// [`ConfigError::NoKeys`] if [`KEYS_VAR`] is unset or empty, and
    /// [`ConfigError::BadKey`] if an entry does not parse.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(&|name| std::env::var_os(name))
    }

    /// [`PasetoVerifier::from_env`], reading through `lookup`
    /// (`db:PR12.24`).
    ///
    /// An issuer, audience or implicit assertion that is absent or empty is
    /// unset. One that is set but not Unicode refuses startup: it used to go
    /// through `.ok()` and quietly become no constraint at all (`db:D-30`).
    ///
    /// # Errors
    ///
    /// As [`PasetoVerifier::from_env`], and [`ConfigError::Setting`] for a
    /// value that is not Unicode.
    pub fn from_lookup(
        lookup: &impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Result<Self, ConfigError> {
        let setting = |name| crate::settings::claim(name, lookup).map_err(ConfigError::Setting);
        let keys = setting(KEYS_VAR)?.ok_or(ConfigError::NoKeys)?;
        Self::new(
            &keys,
            setting(ISSUER_VAR)?.as_deref(),
            setting(AUDIENCE_VAR)?.as_deref(),
            setting(IMPLICIT_VAR)?.as_deref(),
        )
    }

    /// Builds a verifier from explicit configuration.
    ///
    /// `keys` is a comma-separated list of PASERK `k4.public.…` strings.
    ///
    /// # On leaving `audience` unset
    ///
    /// Without it, any token this issuer minted for *any* service is accepted
    /// here. Where one issuer serves several services that is a working
    /// cross-service replay: a token handed to a low-value service can be
    /// presented to this one. It is left optional because a single-service
    /// deployment genuinely does not need it, and made loud here because the
    /// failure is invisible until somebody looks for it.
    ///
    /// # Errors
    ///
    /// [`ConfigError::NoKeys`] if no usable key is present, and
    /// [`ConfigError::BadKey`] naming the first entry that does not parse.
    ///
    /// # Examples
    ///
    /// ```
    /// use openehr_axa::auth::{ConfigError, PasetoVerifier};
    ///
    /// // No key is a refusal to start, never an open service.
    /// assert!(matches!(PasetoVerifier::new(" , ", None, None, None), Err(ConfigError::NoKeys)));
    /// assert!(matches!(
    ///     PasetoVerifier::new("k4.public.not-a-key", None, None, None),
    ///     Err(ConfigError::BadKey { index: 0 })
    /// ));
    /// ```
    pub fn new(
        keys: &str,
        issuer: Option<&str>,
        audience: Option<&str>,
        implicit: Option<&str>,
    ) -> Result<Self, ConfigError> {
        let mut parsed = Vec::new();
        for (index, entry) in keys
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .enumerate()
        {
            parsed.push(
                AsymmetricPublicKey::<V4>::try_from(entry)
                    .map_err(|_| ConfigError::BadKey { index })?,
            );
        }
        if parsed.is_empty() {
            return Err(ConfigError::NoKeys);
        }

        // `ClaimsValidationRules::new()` requires `iat`, `nbf`, and `exp`, and
        // refuses a token whose `exp` has passed.
        //
        // `allow_non_expiring()` is never called, here or anywhere. A
        // non-expiring token is a credential that cannot be withdrawn without
        // rotating the issuer's key for everybody, and this service has no
        // revocation list to make up the difference.
        let mut rules = ClaimsValidationRules::new();
        if let Some(issuer) = issuer {
            rules.validate_issuer_with(issuer);
        }
        if let Some(audience) = audience {
            rules.validate_audience_with(audience);
        }

        Ok(Self {
            keys: parsed,
            rules,
            implicit: implicit.map(|value| value.as_bytes().to_vec()),
        })
    }

    /// Verifies a token and reports who it names.
    ///
    /// Every configured key is tried. Ed25519 verification is cheap and the set
    /// is small, so this costs nothing worth optimising — and it avoids
    /// selecting a key from the token's own footer, which would mean an
    /// attacker-supplied field steering key selection. That is the shape of
    /// mistake this crate chose PASETO to avoid, and reintroducing it one layer
    /// up would be a poor trade.
    ///
    /// # Errors
    ///
    /// A [`Denial`] describing what the caller may act on, and no more.
    pub fn verify(&self, token: &str) -> Result<Principal, Denial> {
        let untrusted =
            UntrustedToken::<Public, V4>::try_from(token).map_err(|_| Denial::Malformed)?;

        // Upgraded only by a signature-verified expiry, so a plain signature
        // failure on a later key cannot mask it.
        let mut denial = Denial::Invalid;
        for key in &self.keys {
            // The default API in pasetors 0.9 is v6. PR12.14 requires v4.
            // Validate claims only after authenticating the signed payload.
            let verified = PublicToken::verify(key, &untrusted, None, self.implicit.as_deref())
                .and_then(|token| Claims::from_string(token.payload()))
                .and_then(|claims| self.rules.validate_claims(&claims).map(|()| claims));
            match verified {
                Ok(claims) => return Principal::from_trusted(&claims),
                Err(PasetoError::ClaimValidation(ClaimValidationError::Exp)) => {
                    denial = Denial::Expired;
                }
                Err(_) => {}
            }
        }
        Err(denial)
    }
}

impl Principal {
    fn from_trusted(claims: &Claims) -> Result<Self, Denial> {
        let string = |name: &str| {
            claims
                .get_claim(name)
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned)
        };
        // A grants claim the service cannot read makes the token invalid, not
        // grant-less: guessing either way would be a policy nobody wrote.
        let grants = crate::authz::Grants::from_claim(claims.get_claim(crate::authz::GRANTS_CLAIM))
            .map_err(|_| Denial::Invalid)?;
        let may_add_templates =
            crate::authz::may_add_templates(claims.get_claim(crate::authz::TEMPLATES_CLAIM))
                .map_err(|_| Denial::Invalid)?;
        // An empty or whitespace-only `sub` names nobody (and cannot become a
        // valid `DV_IDENTIFIER.id` on `POST`/`PUT /ehr`); an empty `name` is
        // treated as absent so `PartyIdentified::new` does not reject it.
        let subject = string("sub")
            .filter(|s| !s.trim().is_empty())
            .ok_or(Denial::NoSubject)?;
        Ok(Self {
            subject,
            name: string("name").filter(|s| !s.is_empty()),
            issuer: string("iss"),
            token_id: string("jti"),
            grants,
            may_add_templates,
        })
    }
}

/// Pulls the token out of an `Authorization` header and verifies it.
///
/// **This function reads one header and no others**, which is the whole of
/// `db:PR12.21`. Anything that looks like an identity elsewhere in the request
/// — a header naming a user, a proxy, or an origin — is not consulted, cannot
/// authenticate, and cannot alter the subject. Adding a fallback here is the
/// single change that would turn this service back into a trusted-header one.
///
/// Split out from the extractor so it can be tested without standing up an
/// [`AppContext`]. What remains in the extractor is the shared-state lookup.
///
/// # Errors
///
/// A [`Denial`], as [`PasetoVerifier::verify`].
pub fn principal_from_headers(
    headers: &HeaderMap,
    verifier: &PasetoVerifier,
) -> Result<Principal, Denial> {
    let value = headers
        .get(header::AUTHORIZATION)
        .ok_or(Denial::Missing)?
        .to_str()
        .map_err(|_| Denial::Malformed)?;
    let (scheme, token) = value.split_once(' ').ok_or(Denial::Malformed)?;
    // RFC 7235 §2.1: the scheme is case-insensitive.
    if !scheme.eq_ignore_ascii_case("Bearer") {
        return Err(Denial::Malformed);
    }
    verifier.verify(token.trim())
}

impl FromRequestParts<AppContext> for Principal {
    type Rejection = Denial;

    // `async fn` with nothing to await, deliberately. Axum's trait declares
    // this method `async`, and extracting a principal from headers is pure
    // computation over data already in hand -- there is no I/O here and there
    // must not be, because an extractor that talked to a database would put a
    // round trip in front of every request including the ones it rejects.
    //
    // `clippy::unused_async_trait_impl` proposes returning `impl Future`
    // instead. That is the same future, spelled in a way that stops matching
    // the trait's own signature, and it buys nothing: `async fn` in a trait
    // impl already compiles to a state machine that is immediately ready.
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "matches the trait's declared shape; there is nothing to await and must not be"
    )]
    async fn from_request_parts(parts: &mut Parts, ctx: &AppContext) -> Result<Self, Denial> {
        let verifier = ctx
            .shared_store
            .get::<SharedVerifier>()
            .ok_or(Denial::NotReady)?;
        principal_from_headers(&parts.headers, &verifier)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{
        AUDIENCE_VAR, ConfigError, Denial, HeaderMap, IMPLICIT_VAR, ISSUER_VAR, KEYS_VAR,
        PasetoVerifier, StatusCode, header, principal_from_headers,
    };
    use axum::http::HeaderValue;
    use pasetors::{
        claims::Claims,
        keys::{AsymmetricKeyPair, Generate},
        paserk::FormatAsPaserk,
        version4::{PublicToken, V4},
    };

    fn paserk(pair: &AsymmetricKeyPair<V4>) -> String {
        let mut out = String::new();
        pair.public.fmt(&mut out).expect("PASERK formats");
        out
    }

    fn signed(pair: &AsymmetricKeyPair<V4>, claims: &Claims) -> String {
        PublicToken::sign(
            &pair.secret,
            &claims.to_string().expect("claims JSON"),
            None,
            None,
        )
        .expect("signs")
    }

    fn subject_claims(subject: &str) -> Claims {
        let mut claims = Claims::new().expect("claims");
        claims.subject(subject).expect("subject");
        claims
    }

    #[test]
    fn a_token_from_the_configured_issuer_names_its_subject() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");

        let principal = verifier
            .verify(&signed(&pair, &subject_claims("clinician-4417")))
            .expect("verifies");

        assert_eq!(principal.subject, "clinician-4417");
    }

    #[test]
    fn a_token_signed_by_another_key_is_refused() {
        let ours = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let theirs = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&ours), None, None, None).expect("verifier");

        assert_eq!(
            verifier.verify(&signed(&theirs, &subject_claims("impostor"))),
            Err(Denial::Invalid)
        );
    }

    #[test]
    fn both_keys_verify_during_a_rotation() {
        let outgoing = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let incoming = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(
            &format!("{},{}", paserk(&outgoing), paserk(&incoming)),
            None,
            None,
            None,
        )
        .expect("verifier");

        for (pair, subject) in [(&outgoing, "before"), (&incoming, "after")] {
            assert_eq!(
                verifier
                    .verify(&signed(pair, &subject_claims(subject)))
                    .expect("verifies")
                    .subject,
                subject
            );
        }
    }

    #[test]
    fn an_expired_token_is_distinguishable_from_an_invalid_one() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");
        let mut claims = subject_claims("clinician-4417");
        claims.expiration("2020-01-01T00:00:00+00:00").expect("exp");

        assert_eq!(
            verifier.verify(&signed(&pair, &claims)),
            Err(Denial::Expired)
        );
    }

    #[test]
    fn a_non_expiring_token_is_refused() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");
        let mut claims = subject_claims("clinician-4417");
        claims.non_expiring();

        // Not `Expired`: there is no expiry to have passed. The rules refuse it
        // for being unwithdrawable, which is a different complaint.
        assert_eq!(
            verifier.verify(&signed(&pair, &claims)),
            Err(Denial::Invalid)
        );
    }

    #[test]
    fn a_token_naming_nobody_is_refused() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");

        assert_eq!(
            verifier.verify(&signed(&pair, &Claims::new().expect("claims"))),
            Err(Denial::NoSubject)
        );
        // A whitespace-only `sub` names nobody even though `pasetors` accepts it.
        let mut blank = Claims::new().expect("claims");
        blank.subject("   ").expect("sub");
        assert_eq!(
            verifier.verify(&signed(&pair, &blank)),
            Err(Denial::NoSubject),
            "whitespace-only subject must be refused"
        );
        // An empty `name` claim is treated as absent rather than causing a 500
        // when constructing `PARTY_IDENTIFIED` on `POST /ehr`.
        let mut empty_name = subject_claims("clinician-4417");
        empty_name.add_additional("name", "").expect("name");
        let principal = verifier
            .verify(&signed(&pair, &empty_name))
            .expect("empty name is absent");
        assert_eq!(principal.name, None);
    }

    #[test]
    fn a_token_for_another_audience_is_refused() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier =
            PasetoVerifier::new(&paserk(&pair), None, Some("openehr-axa"), None).expect("verifier");
        let mut claims = subject_claims("clinician-4417");
        claims.audience("some-other-service").expect("audience");

        assert_eq!(
            verifier.verify(&signed(&pair, &claims)),
            Err(Denial::Invalid)
        );
    }

    #[test]
    fn an_implicit_assertion_binds_the_token_to_one_environment() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier =
            PasetoVerifier::new(&paserk(&pair), None, None, Some("production")).expect("verifier");
        let claims = subject_claims("clinician-4417");

        let staging = PublicToken::sign(
            &pair.secret,
            &claims.to_string().expect("claims JSON"),
            None,
            Some(b"staging"),
        )
        .expect("signs");
        assert_eq!(verifier.verify(&staging), Err(Denial::Invalid));

        let production = PublicToken::sign(
            &pair.secret,
            &claims.to_string().expect("claims JSON"),
            None,
            Some(b"production"),
        )
        .expect("signs");
        assert!(verifier.verify(&production).is_ok());
    }

    /// `db:PR12.24`: a lookup holding exactly the given settings.
    fn settings(
        pairs: Vec<(&'static str, std::ffi::OsString)>,
    ) -> impl Fn(&str) -> Option<std::ffi::OsString> {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn an_empty_audience_is_unset_as_the_compose_default_needs() {
        // `compose.yaml` passes `${OPENEHR_PASETO_AUDIENCE:-}`, which is empty
        // when the operator sets nothing. Taken as a configured audience, it
        // refused the documented throwaway token, which carries none.
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::from_lookup(&settings(vec![
            (KEYS_VAR, paserk(&pair).into()),
            (AUDIENCE_VAR, "".into()),
        ]))
        .expect("verifier");
        assert!(
            verifier
                .verify(&signed(&pair, &subject_claims("clinician-4417")))
                .is_ok()
        );
    }

    #[test]
    fn a_configured_audience_read_from_settings_stays_enforced() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::from_lookup(&settings(vec![
            (KEYS_VAR, paserk(&pair).into()),
            (AUDIENCE_VAR, "openehr-axa".into()),
        ]))
        .expect("verifier");
        let mut other = subject_claims("clinician-4417");
        other.audience("some-other-service").expect("audience");
        assert_eq!(
            verifier.verify(&signed(&pair, &other)),
            Err(Denial::Invalid)
        );
        let mut ours = subject_claims("clinician-4417");
        ours.audience("openehr-axa").expect("audience");
        assert!(verifier.verify(&signed(&pair, &ours)).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_claim_setting_that_is_not_unicode_refuses_startup_rather_than_vanishing() {
        use std::os::unix::ffi::OsStringExt as _;
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        for name in [ISSUER_VAR, AUDIENCE_VAR, IMPLICIT_VAR] {
            let error = PasetoVerifier::from_lookup(&settings(vec![
                (KEYS_VAR, paserk(&pair).into()),
                (name, std::ffi::OsString::from_vec(vec![0x61, 0xff])),
            ]))
            .expect_err("not Unicode");
            assert!(
                matches!(&error, ConfigError::Setting(m) if m.starts_with(name)),
                "{error}"
            );
        }
        assert!(matches!(
            PasetoVerifier::from_lookup(&settings(vec![])),
            Err(ConfigError::NoKeys)
        ));
    }

    #[test]
    fn a_local_token_is_not_accepted_as_a_public_one() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");

        // The header is the algorithm. There is no field a caller can set to
        // make a `v4.local` token be checked as `v4.public`.
        let signed = signed(&pair, &subject_claims("clinician-4417"));
        let swapped = signed.replacen("v4.public.", "v4.local.", 1);
        assert_eq!(verifier.verify(&swapped), Err(Denial::Malformed));
    }

    fn bearer(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_str(value).expect("header"),
        );
        headers
    }

    #[test]
    fn the_authorization_header_is_parsed_case_insensitively() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");
        let token = signed(&pair, &subject_claims("clinician-4417"));

        // RFC 7235 §2.1. A client sending `bearer` is a client that works
        // against every other server and would silently fail here.
        for scheme in ["Bearer", "bearer", "BEARER"] {
            let headers = bearer(&format!("{scheme} {token}"));
            assert_eq!(
                principal_from_headers(&headers, &verifier)
                    .expect("verifies")
                    .subject,
                "clinician-4417"
            );
        }
    }

    #[test]
    fn a_request_with_no_token_is_distinguished_from_one_with_a_bad_token() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");
        let token = signed(&pair, &subject_claims("clinician-4417"));

        assert_eq!(
            principal_from_headers(&HeaderMap::new(), &verifier),
            Err(Denial::Missing)
        );
        for value in [
            "Basic dXNlcjpwYXNz",
            &token,
            &format!("Bearer{token}"),
            "Bearer ",
        ] {
            assert_eq!(
                principal_from_headers(&bearer(value), &verifier),
                Err(Denial::Malformed),
                "{value}"
            );
        }
    }

    /// Headers a deployment might once have been asked to trust.
    const SPOOFED: [&str; 6] = [
        "x-principal",
        "x-forwarded-user",
        "x-on-behalf-of",
        "x-provenance",
        "remote-user",
        "x-authenticated-user",
    ];

    #[test]
    fn a_spoofed_identity_header_neither_authenticates_nor_overrides() {
        use axum::http::HeaderName;

        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");
        let token = signed(&pair, &subject_claims("clinician-4417"));

        let spoof = |base: HeaderMap| {
            let mut headers = base;
            for name in SPOOFED {
                headers.insert(
                    HeaderName::from_static(name),
                    HeaderValue::from_static("chief-medical-officer"),
                );
            }
            headers
        };

        // Alone, none of them is a credential. A service that fell back to one
        // of these would be a trusted-header service again, and the fallback is
        // exactly one `else` away (PR12.21).
        assert_eq!(
            principal_from_headers(&spoof(HeaderMap::new()), &verifier),
            Err(Denial::Missing)
        );

        // Alongside a valid token, they do not win, tie, or contribute. The
        // subject is whoever the issuer signed for, unchanged.
        assert_eq!(
            principal_from_headers(&spoof(bearer(&format!("Bearer {token}"))), &verifier)
                .expect("verifies")
                .subject,
            "clinician-4417"
        );
    }

    #[test]
    fn a_refusal_carries_a_challenge_and_never_the_reason_it_failed() {
        use axum::response::IntoResponse as _;

        let missing = Denial::Missing.into_response();
        assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
        // RFC 6750 §3: no credentials, so a bare challenge with no error code.
        assert_eq!(
            missing.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            "Bearer"
        );

        for denial in [Denial::Invalid, Denial::NoSubject] {
            let response = denial.into_response();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            let challenge = response
                .headers()
                .get(header::WWW_AUTHENTICATE)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            assert!(challenge.contains("invalid_token"), "{challenge}");
            // A caller that presents an unsigned token and one that presents a
            // token naming nobody get the same sentence. Telling them apart
            // would turn this endpoint into an oracle for shaping a forgery.
            assert!(challenge.contains("could not be verified"), "{challenge}");
        }

        // Not a 401: the caller has nothing to fix.
        assert_eq!(
            Denial::NotReady.into_response().status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn no_key_is_a_refusal_to_start_rather_than_a_default() {
        assert!(matches!(
            PasetoVerifier::new("", None, None, None),
            Err(ConfigError::NoKeys)
        ));
        assert!(matches!(
            PasetoVerifier::new("   ,  ", None, None, None),
            Err(ConfigError::NoKeys)
        ));
    }

    #[test]
    fn a_malformed_key_names_its_position_and_not_its_value() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let message = PasetoVerifier::new(
            &format!("{},k4.public.not-a-key", paserk(&pair)),
            None,
            None,
            None,
        )
        .expect_err("refuses")
        .to_string();

        assert!(message.contains("entry 1"), "{message}");
        assert!(!message.contains("not-a-key"), "{message}");
    }

    /// Each denial is answered as RFC 6750 says. A request with no credentials
    /// gets a bare challenge; bad credentials get `invalid_token` and a
    /// description that says which kind, and nothing about the record; a
    /// service still starting is `503`, not the caller's fault.
    #[test]
    fn every_denial_answers_with_its_own_status_and_challenge() {
        use axum::response::IntoResponse as _;
        let answer = |denial: Denial| {
            let response = denial.into_response();
            let challenge = response
                .headers()
                .get(header::WWW_AUTHENTICATE)
                .map(|v| v.to_str().expect("ASCII").to_owned());
            (response.status(), challenge)
        };
        assert_eq!(
            answer(Denial::Missing),
            (StatusCode::UNAUTHORIZED, Some("Bearer".to_owned()))
        );
        for (denial, says) in [
            (Denial::Malformed, "expected Authorization"),
            (Denial::Expired, "has expired"),
            (Denial::Invalid, "could not be verified"),
            (Denial::NoSubject, "could not be verified"),
        ] {
            let (status, challenge) = answer(denial);
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{denial:?}");
            let challenge = challenge.expect("a challenge");
            assert!(
                challenge.starts_with("Bearer error=\"invalid_token\"") && challenge.contains(says),
                "{denial:?}: {challenge}"
            );
        }
        assert_eq!(
            answer(Denial::NotReady),
            (StatusCode::SERVICE_UNAVAILABLE, None)
        );
    }

    /// With an issuer configured, only that issuer's tokens verify.
    #[test]
    fn a_configured_issuer_refuses_a_token_from_another() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), Some("https://idp.example"), None, None)
            .expect("verifier");
        let mut ours = subject_claims("clinician-4417");
        ours.issuer("https://idp.example").expect("iss");
        let mut theirs = subject_claims("clinician-4417");
        theirs.issuer("https://elsewhere.example").expect("iss");

        assert!(verifier.verify(&signed(&pair, &ours)).is_ok());
        assert_eq!(
            verifier.verify(&signed(&pair, &theirs)),
            Err(Denial::Invalid)
        );
        // No issuer at all is not the configured one either.
        assert_eq!(
            verifier.verify(&signed(&pair, &subject_claims("clinician-4417"))),
            Err(Denial::Invalid)
        );
    }

    /// A header value that is not visible ASCII cannot be a bearer token, and
    /// is malformed rather than missing.
    #[test]
    fn a_non_ascii_authorization_header_is_malformed() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let verifier = PasetoVerifier::new(&paserk(&pair), None, None, None).expect("verifier");
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_bytes(b"Bearer \xff").expect("a header value"),
        );
        assert_eq!(
            principal_from_headers(&headers, &verifier).map(|_| ()),
            Err(Denial::Malformed)
        );
    }
}
