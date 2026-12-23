//! Verified PostgreSQL transport (`db:O10.7`, `db:O10.18`).
//!
//! The live cases are provisioned by `scripts/verify-store.sh`: one server
//! presents a certificate for `localhost`, and another offers plaintext only.

use openehr_postgresql::PostgresqlStore;
use openehr_store::StoreError;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject as _;
use rustls::{ClientConfig, RootCertStore};
use std::sync::Arc;
use tokio_postgres_rustls::MakeRustlsConnect;

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(
        std::env::var(name).unwrap_or_else(|_| panic!("set {name} or run verify-store.sh")),
    )
    .unwrap_or_else(|error| panic!("read {name}: {error}"))
}

fn params(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} or run verify-store.sh"))
}

fn refused(result: Result<PostgresqlStore, StoreError>, accepted: &str) -> StoreError {
    match result {
        Ok(_) => panic!("{accepted}"),
        Err(error) => error,
    }
}

#[test]
fn an_empty_or_malformed_ca_is_refused_before_a_socket_is_opened() {
    let unreachable = "host=127.0.0.1 port=1 user=none dbname=none";
    for malformed in [
        b"".as_slice(),
        b"not a certificate".as_slice(),
        // Three bytes that are well-formed PEM and no certificate.
        b"-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n".as_slice(),
        // A certificate section whose contents were damaged in transit.
        b"-----BEGIN CERTIFICATE-----\n!!!!\n-----END CERTIFICATE-----\n".as_slice(),
    ] {
        let error = refused(
            PostgresqlStore::connect_with_ca(unreachable, malformed),
            "an invalid trust store was accepted",
        );
        assert!(error.to_string().contains("TLS trust store"));
        assert!(!error.to_string().contains("127.0.0.1"));
    }
}

/// The parameters hold a password, so an error about them must not repeat them.
#[test]
#[ignore = "needs the TLS-enabled server provisioned by scripts/verify-store.sh"]
fn unreadable_connection_parameters_are_refused_and_not_repeated() {
    let error = refused(
        PostgresqlStore::connect_with_ca(
            "host=localhost password=Zyxwv-Canary port=not-a-port",
            &bytes("OPENEHR_POSTGRESQL_CA"),
        ),
        "a port that is not a number was accepted",
    );
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    assert!(!error.to_string().contains("Zyxwv-Canary"), "{error}");
}

#[test]
#[ignore = "needs the TLS-enabled server provisioned by scripts/verify-store.sh"]
fn a_trusted_certificate_for_the_configured_name_connects() {
    let mut store = PostgresqlStore::connect_with_ca(
        &params("OPENEHR_POSTGRESQL_URL"),
        &bytes("OPENEHR_POSTGRESQL_CA"),
    )
    .expect("trusted TLS connection");
    store.client().simple_query("SELECT 1").expect("query");
}

/// `connect` trusts the platform's roots, and only those. The test server's
/// certificate is issued by a private CA no platform trusts, so a `connect`
/// that reached it would be one that verified nothing. Before this test, only
/// a doctest (which coverage does not count, and which never opens a socket)
/// called `connect` at all.
#[test]
#[ignore = "needs the TLS-enabled server provisioned by scripts/verify-store.sh"]
fn the_platform_roots_do_not_trust_a_private_ca() {
    let error = refused(
        PostgresqlStore::connect(&params("OPENEHR_POSTGRESQL_URL")),
        "a certificate from a private CA was accepted against the platform roots",
    );
    assert!(matches!(error, StoreError::Engine { .. }), "{error:?}");
    assert!(!error.to_string().contains("openehr_Passw0rd"));
}

#[test]
#[ignore = "needs the TLS-enabled server provisioned by scripts/verify-store.sh"]
fn a_certificate_for_another_server_name_is_refused() {
    let error = refused(
        PostgresqlStore::connect_with_ca(
            &params("OPENEHR_POSTGRESQL_WRONG_HOST_URL"),
            &bytes("OPENEHR_POSTGRESQL_CA"),
        ),
        "a certificate for localhost was accepted for wrong.example",
    );
    assert!(!error.to_string().contains("openehr_Passw0rd"));
}

#[test]
#[ignore = "needs the TLS-enabled server provisioned by scripts/verify-store.sh"]
fn a_certificate_from_an_unknown_issuer_is_refused() {
    let error = refused(
        PostgresqlStore::connect_with_ca(
            &params("OPENEHR_POSTGRESQL_URL"),
            &bytes("OPENEHR_POSTGRESQL_WRONG_CA"),
        ),
        "an untrusted issuer was accepted",
    );
    assert!(!error.to_string().contains("openehr_Passw0rd"));
}

#[test]
#[ignore = "needs the plaintext server provisioned by scripts/verify-store.sh"]
fn a_plaintext_only_server_is_refused_without_fallback() {
    let error = refused(
        PostgresqlStore::connect_with_ca(
            &params("OPENEHR_POSTGRESQL_PLAINTEXT_URL"),
            &bytes("OPENEHR_POSTGRESQL_CA"),
        ),
        "sslmode=disable overrode the connector's mandatory TLS policy",
    );
    assert!(!error.to_string().contains("openehr_Passw0rd"));
}

#[test]
#[ignore = "needs the hybrid-only server provisioned by scripts/verify-store.sh"]
fn a_server_offering_only_the_hybrid_group_is_reached() {
    // The main server's `ssl_groups` is `X25519MLKEM768` alone, so a
    // connection exists only if that group was negotiated (`db:O10.22`).
    let mut store = PostgresqlStore::connect_with_ca(
        &params("OPENEHR_POSTGRESQL_URL"),
        &bytes("OPENEHR_POSTGRESQL_CA"),
    )
    .expect("hybrid key exchange");
    store.client().simple_query("SELECT 1").expect("query");
}

#[test]
#[ignore = "needs the classical-group server provisioned by scripts/verify-store.sh"]
fn a_server_offering_only_classical_groups_is_still_reached() {
    let mut store = PostgresqlStore::connect_with_ca(
        &params("OPENEHR_POSTGRESQL_CLASSICAL_URL"),
        &bytes("OPENEHR_POSTGRESQL_CA"),
    )
    .expect("classical fallback");
    store.client().simple_query("SELECT 1").expect("query");
}

#[test]
#[ignore = "needs the hybrid-only server provisioned by scripts/verify-store.sh"]
fn the_hybrid_only_server_refuses_a_client_without_the_hybrid() {
    // The negative control for the test above: without it, a server that
    // ignored `ssl_groups` would let that test pass on a classical group.
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519];
    let mut roots = RootCertStore::empty();
    for certificate in CertificateDer::pem_slice_iter(&bytes("OPENEHR_POSTGRESQL_CA")) {
        roots.add(certificate.expect("pem")).expect("root");
    }
    let tls = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    let mut config: postgres::Config = params("OPENEHR_POSTGRESQL_URL").parse().expect("params");
    config.ssl_mode(postgres::config::SslMode::Require);
    assert!(config.connect(MakeRustlsConnect::new(tls)).is_err());
}
