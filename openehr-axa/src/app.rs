//! The application: its routes, its startup, and its tasks.

use axa::{
    AppContext, Result,
    cli::{Cli, Command},
    config::{Defaults, MB},
    routes::AppRoutes,
    server,
    task::Tasks,
};
use axum::{
    Router as AxumRouter,
    body::Body,
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::IntoResponse as _,
};
use openehr_sqlite::SqliteStore;
use openehr_store::Store as _;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower_governor::{governor::GovernorConfigBuilder, key_extractor::GlobalKeyExtractor};

use crate::access::{AccessLog, SharedAccessLog};
use crate::auth::{PasetoVerifier, SharedVerifier};

/// Default burst of clinical requests let through before the limiter answers
/// `429`. Overridable with [`RATE_LIMIT_BURST_VAR`].
const RATE_LIMIT_BURST: u32 = 50;

/// Default steady-state clinical requests per second replenished after a burst
/// is spent. Overridable with [`RATE_LIMIT_PER_SECOND_VAR`].
const RATE_LIMIT_PER_SECOND: u32 = 25;

/// Environment variable overriding the rate limiter's burst size. Optional.
pub const RATE_LIMIT_BURST_VAR: &str = "OPENEHR_RATE_LIMIT_BURST";

/// Environment variable overriding the rate limiter's steady-state requests
/// per second. Optional.
pub const RATE_LIMIT_PER_SECOND_VAR: &str = "OPENEHR_RATE_LIMIT_PER_SECOND";

/// Clinical request rate-limit settings (`db:O10.21`, `db:PR12.24`).
///
/// Applied to clinical routes only — `/_health/*` probes are exempt so
/// orchestrator liveness and readiness checks cannot be starved into `429` by
/// clinical traffic or unauthenticated floods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimit {
    /// Burst size before `429` begins.
    pub burst: NonZeroU32,
    /// Steady-state requests per second replenished after a burst.
    pub per_second: NonZeroU32,
}

impl Default for RateLimit {
    fn default() -> Self {
        Self {
            burst: NonZeroU32::new(RATE_LIMIT_BURST).expect("default burst is non-zero"),
            per_second: NonZeroU32::new(RATE_LIMIT_PER_SECOND)
                .expect("default per-second rate is non-zero"),
        }
    }
}

impl RateLimit {
    /// Reads optional rate-limit overrides from the process environment.
    ///
    /// # Errors
    ///
    /// Returns a message naming the variable if either setting is not valid
    /// Unicode or is not a positive integer in `1..=1_000_000_000`.
    pub fn from_env() -> std::result::Result<Self, String> {
        Self::from_lookup(&|name| std::env::var_os(name))
    }

    /// [`RateLimit::from_env`], reading through `lookup` (`db:PR12.24`).
    ///
    /// # Errors
    ///
    /// As [`RateLimit::from_env`].
    ///
    /// # Examples
    ///
    /// ```
    /// use std::ffi::OsString;
    ///
    /// use openehr_axa::app::{RATE_LIMIT_BURST_VAR, RateLimit};
    ///
    /// let set = |value: &'static str| {
    ///     move |name: &str| (name == RATE_LIMIT_BURST_VAR).then(|| OsString::from(value))
    /// };
    /// assert_eq!(RateLimit::from_lookup(&set("100"))?.burst.get(), 100);
    /// // Unset is the default; zero and junk refuse startup rather than guess.
    /// assert_eq!(RateLimit::from_lookup(&|_: &str| None)?, RateLimit::default());
    /// assert!(RateLimit::from_lookup(&set("0")).is_err());
    /// assert!(RateLimit::from_lookup(&set("lots")).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn from_lookup(
        lookup: &impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> std::result::Result<Self, String> {
        let parse = |name: &str, default: NonZeroU32| -> std::result::Result<NonZeroU32, String> {
            let Some(raw) = crate::settings::claim(name, lookup)? else {
                return Ok(default);
            };
            let value = raw
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|&n| (1..=1_000_000_000).contains(&n))
                .and_then(NonZeroU32::new)
                .ok_or_else(|| {
                    format!("{name} must be a positive integer (1..=1000000000); refusing to start")
                })?;
            Ok(value)
        };
        let defaults = Self::default();
        Ok(Self {
            burst: parse(RATE_LIMIT_BURST_VAR, defaults.burst)?,
            per_second: parse(RATE_LIMIT_PER_SECOND_VAR, defaults.per_second)?,
        })
    }
}

/// The store, shared across requests.
///
/// A `Mutex` because [`openehr_store::Store`] takes `&mut self` for anything
/// that writes, and `rusqlite::Connection` is `Send` and not `Sync`. Serialising
/// requests through one connection is the honest arrangement for the embedded
/// engine: `SQLite` serialises writers anyway, and pretending otherwise with a
/// pool would add contention somewhere less visible.
pub type SharedOpenehrStore = Arc<Mutex<SqliteStore>>;

/// Opens and installs the store.
///
/// The server's opener, used by [`prepare`]. The inspection tasks do **not**
/// use it: they open read-only through [`open_store_read_only`], because an
/// inspector that creates and installs turns a mistyped backup path into a new
/// empty store (`db:O10.20`, `db:D-27`). Both read the same path setting
/// (`configured_path`, private), so the default database cannot drift between the
/// server and the tools that inspect what it wrote. A task does not get
/// `prepare` — `app::run` builds the context and runs it directly — so it
/// opens its own store either way.
///
/// # Errors
///
/// Returns [`axa::Error::Message`] if the file cannot be opened or the
/// schema cannot be installed — including when the database was built under a
/// different schema version, which is refused rather than half-served
/// (`db:O10.15`).
pub fn open_store() -> Result<SqliteStore> {
    open_store_at(&configured_path()?)
}

/// The database path the service uses: `OPENEHR_SQLITE_PATH`, or
/// `openehr.sqlite3` when it is unset.
///
/// Requires a filesystem path (`db:PR12.24`, `db:D-60`).
fn configured_path() -> Result<std::path::PathBuf> {
    configured_path_from(&|name| std::env::var_os(name)).map_err(axa::Error::Message)
}

/// The database path the service uses, reading through `lookup` rather than
/// the process environment (`db:PR12.24`): what [`open_store`] and
/// [`open_store_read_only`] read, exposed so that a preflight
/// (`openehr-server check`) can report it without opening the store through
/// the creating opener, and without a copy of these rules that could drift.
///
/// # Errors
///
/// A message naming `OPENEHR_SQLITE_PATH` when it is not Unicode, is empty,
/// is `:memory:`, or is a SQLite URI.
pub fn configured_path_from(
    lookup: &impl Fn(&str) -> Option<std::ffi::OsString>,
) -> std::result::Result<std::path::PathBuf, String> {
    match lookup("OPENEHR_SQLITE_PATH") {
        // RCA-IN-3: absent only. An unset variable means the default file.
        None => Ok(std::path::PathBuf::from("openehr.sqlite3")),
        Some(raw) => {
            // RCA-IN-4: a supplied but unusable setting stops startup.
            let path = raw
                .into_string()
                .map_err(|_| "OPENEHR_SQLITE_PATH is not valid Unicode".to_owned())?;
            require_file_path(&path)?;
            Ok(std::path::PathBuf::from(path))
        }
    }
}

/// SQLite interprets `file:` names as URIs. Even a named database can be
/// disposable through URI options. Reject the scheme before SQLite decodes
/// anything, so preflight and the writable opener agree (`db:D-60`).
fn require_file_path(path: &str) -> std::result::Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case(":memory:")
        || trimmed
            .split_once(':')
            .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("file"))
    {
        return Err("OPENEHR_SQLITE_PATH requires a persistent file path; blank paths, :memory: and SQLite URIs are refused".to_owned());
    }
    Ok(())
}

/// Opens an existing store **read-only**, for the inspection tasks
/// (`db:O10.20`): `path` when given, otherwise the service's own database.
///
/// Not [`open_store_at`]: that one creates and installs, which is right for a
/// server starting on an empty volume and wrong for a tool pointed at a
/// backup. Through it, a mistyped backup path became a new six-table database
/// and `checkpoint` printed an empty witness with exit 0 (`db:D-27`).
///
/// # Errors
///
/// Returns [`axa::Error::Message`] if the file does not exist, cannot be
/// opened, or holds no installed schema of this build's version.
pub fn open_store_read_only(path: Option<&std::path::Path>) -> Result<SqliteStore> {
    let path = match path {
        Some(path) => path.to_path_buf(),
        None => configured_path()?,
    };
    SqliteStore::open_read_only(&path)
        .map_err(|e| axa::Error::Message(format!("{}: {e}", path.display())))
}

/// Opens and installs the store at an explicit path.
///
/// Separate from [`open_store`] so that a caller can name the database instead
/// of setting a process-wide variable. That is what a task needs to verify a
/// **restored backup** — the copy an operator most wants checked, and the one
/// that is never at the path the running service uses (`db:O10.19`).
///
/// # Errors
///
/// As [`open_store`]. Also refuses blank paths, `:memory:` and SQLite URIs.
pub fn open_store_at(path: &std::path::Path) -> Result<SqliteStore> {
    require_file_path(&path.to_string_lossy()).map_err(axa::Error::Message)?;
    let mut store = SqliteStore::open(path).map_err(|e| axa::Error::Message(e.to_string()))?;
    store
        .install()
        .map_err(|e| axa::Error::Message(e.to_string()))?;
    Ok(store)
}

/// The service name, as `--help` and the log report it.
#[must_use]
pub fn app_name() -> &'static str {
    env!("CARGO_CRATE_NAME")
}

/// The version, with the build it came from.
#[must_use]
pub fn app_version() -> String {
    format!(
        "{} ({})",
        env!("CARGO_PKG_VERSION"),
        option_env!("BUILD_SHA")
            .or(option_env!("GITHUB_SHA"))
            .unwrap_or("dev")
    )
}

/// The route groups, on whatever `base` already carries.
fn add_routes(base: AppRoutes) -> AppRoutes {
    base.add_route(controllers_routes::metadata())
        .add_route(controllers_routes::ehr())
        .add_route(controllers_routes::ehr_status())
        .add_route(controllers_routes::versioned_ehr_status())
        .add_route(controllers_routes::versioned_ehr_status_versions())
        .add_route(controllers_routes::versioned_composition())
        .add_route(controllers_routes::contribution())
        .add_route(controllers_routes::composition())
        .add_route(controllers_routes::query())
        .add_route(controllers_routes::template())
}

/// The clinical routes alone.
///
/// What the HTTP tests mount, so that a test of a status code is not also a
/// test of the health endpoints.
#[must_use]
pub fn routes() -> AppRoutes {
    add_routes(AppRoutes::empty())
}

/// The clinical routes and Axa's `/_health/*` endpoints: what the server runs.
#[must_use]
pub fn service_routes() -> AppRoutes {
    add_routes(AppRoutes::with_default_routes())
}

/// Opens the store and builds the verifier, **before the server listens and
/// not lazily**.
///
/// Initialising the store later left every request answering `503` while the
/// health check stayed green — the worst combination available, because a
/// load balancer keeps a wholly broken instance in rotation and reports it
/// healthy.
///
/// The verifier is built **first**, and its failure is fatal. A service
/// that could not read its verification key and started anyway would serve
/// an entire EHR to anyone who asked, with a green health check and no
/// symptom (`db:PR12.16`). Ordering it before the store means the
/// unconfigured case cannot reach a state where it holds an open database.
///
/// # Errors
///
/// [`axa::Error::Message`] if the verification key is absent or malformed, if
/// the access log is configured and cannot be opened, if a configured template
/// cannot be read, or if the store cannot be opened (see [`open_store`]).
pub fn prepare(ctx: &AppContext) -> Result<()> {
    let verifier = PasetoVerifier::from_env().map_err(|e| axa::Error::Message(e.to_string()))?;

    // Before the store, for the same reason as the verifier: a service
    // configured to audit reads and unable to write the log must not reach
    // a state where it holds an open database (`db:PR12.6`).
    let access_log = AccessLog::from_env().map_err(axa::Error::Message)?;
    // The service's own system id (`db:S1.22`), refused at startup if unusable,
    // like every other setting (`db:PR12.24`).
    let system_id = crate::controllers::ehr::system_id_from(&|name| std::env::var_os(name))
        .map_err(axa::Error::Message)?;
    ctx.shared_store.insert(system_id);

    // The templates records are held to (`db:S1.26`), read before any request.
    if let Some(templates) = crate::templates::from_lookup(&|name| std::env::var_os(name))
        .map_err(axa::Error::Message)?
    {
        ctx.shared_store
            .insert::<crate::templates::SharedTemplates>(Arc::new(std::sync::RwLock::new(
                templates,
            )));
    }

    // Rate-limit overrides (`db:PR12.24`), refused if malformed or zero.
    let rate_limit = RateLimit::from_env().map_err(axa::Error::Message)?;
    ctx.shared_store.insert(rate_limit);

    install(ctx, verifier, access_log, open_store()?);
    Ok(())
}

/// Layers a request-rate limit over the whole router — the perimeter
/// protection `PHI.md`'s deployment statement names, and the only one
/// this crate can offer for itself: TLS, and defence against a genuinely
/// distributed flood, are the reverse proxy's job, stated as such rather
/// than half-built here.
///
/// The key is [`GlobalKeyExtractor`], not the crate's own default
/// (peer IP), deliberately: behind the reverse proxy every deployment of
/// this service is meant to sit behind (`PHI.md`), the peer IP this
/// process sees is the proxy's, not the caller's, so a per-IP limiter
/// would silently become a per-proxy one — no different from a global
/// limit, except that it looks like more protection than it is. The
/// honest alternative, trusting `X-Forwarded-For` to recover the real
/// caller, is the same shape of mistake `auth.rs`'s own module doc
/// refuses for identity — a header believed because of where it is
/// expected to arrive from — and rate limiting is not worth reopening it
/// for. One consequence follows from the choice: this limits the
/// service's *total* load, not any one caller's, which is what
/// [`SharedOpenehrStore`]'s single serialised connection can actually be
/// overwhelmed by (`AGENTS.md`'s own reasoning for that `Mutex`, echoed
/// here). Per-caller throttling would need identity — the verified
/// PASETO subject — and this layer runs on every request, including the
/// unauthenticated ones a flood is made of, so it cannot be keyed on a
/// claim this early.
///
/// Layers the default clinical request-rate limit over `router`, exempting
/// `/_health/*` probes (`db:O10.21`).
///
/// # Errors
///
/// As [`with_rate_limit_config`].
pub fn with_rate_limit(router: AxumRouter) -> Result<AxumRouter> {
    with_rate_limit_config(router, RateLimit::default())
}

/// Layers a configured clinical request-rate limit over `router`, exempting
/// `/_health/*` probes so orchestrator health checks cannot be starved into
/// `429` by clinical traffic or unauthenticated floods (`db:O10.21`).
///
/// # Errors
///
/// Returns [`axa::Error::Message`] if `governor` rejects the period or burst.
pub fn with_rate_limit_config(router: AxumRouter, limit: RateLimit) -> Result<AxumRouter> {
    let period = Duration::from_nanos(1_000_000_000 / u64::from(limit.per_second.get()));
    let mut builder = GovernorConfigBuilder::default().key_extractor(GlobalKeyExtractor);
    builder.period(period).burst_size(limit.burst.get());
    let governor_config = Arc::new(builder.finish().ok_or_else(|| {
        axa::Error::Message("rate limiter: burst and per-second rate must be non-zero".to_owned())
    })?);
    Ok(router.layer(middleware::from_fn(
        move |request: Request<Body>, next: Next| {
            let config = Arc::clone(&governor_config);
            async move {
                let path = request.uri().path();
                if path == "/_health" || path.starts_with("/_health/") {
                    return next.run(request).await;
                }
                if config.limiter().check_key(&()).is_err() {
                    return axa::Error::with_detail(
                        StatusCode::TOO_MANY_REQUESTS,
                        "rate limit exceeded".to_owned(),
                    )
                    .into_response();
                }
                next.run(request).await
            }
        },
    )))
}

/// The settings Axa reads, with this service's own defaults.
///
/// The port and the 8 MB body limit are the ones the Loco configuration files this service used to carry
/// carried, so a proxy or health check pointed at the old service still finds
/// this one. The service has no database of Axa's (an empty name): its store is
/// `openehr-store`, opened by [`prepare`].
#[must_use]
pub fn defaults() -> Defaults {
    Defaults {
        database: "",
        port: 5150,
        body_limit: 8 * MB,
        request_timeout_seconds: Some(10),
        ..Defaults::default()
    }
}

/// The finished router: the clinical routes and the health endpoints, the
/// rate limit, and then Axa's standard middleware.
///
/// In that order on purpose. A layer added *after* the standard middleware sits
/// outside it, so the limiter's `429` would carry no request id and no
/// security headers, and would escape the timeout and panic protection.
///
/// # Errors
///
/// As [`with_rate_limit`], or if the middleware cannot be applied.
pub fn router(ctx: &AppContext) -> Result<AxumRouter> {
    let limit = ctx.shared_store.get::<RateLimit>().unwrap_or_default();
    service_routes().into_app_with(ctx.clone(), |r| with_rate_limit_config(r, limit))
}

/// Runs one command line: serve, run a task, check the configuration, or ask a
/// running instance whether it is healthy.
///
/// # Errors
///
/// Whatever the command fails with, so that `main` exits non-zero.
pub async fn run(cli: Cli) -> Result<()> {
    let environment = cli.environment();
    // `check` and `health` are answered before anything is opened, so they
    // work with the store missing.
    if let Some(answered) = axa::cli::answer(&cli, &environment, &defaults()).await {
        return answered;
    }
    // `Config::for_task` for a task, which does not listen and so must not be
    // refused for a listener-only setting; `Config::from_env` otherwise; the
    // command line's `--binding` and `--port` applied either way.
    let config = cli.config(&environment, &defaults())?;
    axa::logger::init(app_name(), &config.logger);
    let ctx = AppContext::new(environment, (), config);
    execute(cli.command, &ctx).await
}

/// Runs a command that needs the service's context.
///
/// # Errors
///
/// Whatever the command fails with, and for a command that needs no context:
/// [`run`] has answered those already, and one that arrives here was not run, so
/// it must not exit as though it had been.
async fn execute(command: Command, ctx: &AppContext) -> Result<()> {
    match command {
        Command::Start { .. } => {
            prepare(ctx)?;
            let server_config = ctx.config.server.clone();
            server::serve(router(ctx)?, &server_config).await
        }
        // A task opens its own store: `prepare` is not on this path (see
        // [`crate::tasks`]). With no name, the task list is printed.
        Command::Task { name, params } => tasks().run_or_list(name.as_deref(), ctx, &params).await,
        Command::Db { .. } => Err(axa::Error::Message(
            "this service has no database of Axa's: its store is openehr-store, \
             installed when it starts (db:O10.14)"
                .to_owned(),
        )),
        Command::Check | Command::Health { .. } => Err(axa::Error::Message(
            "`check` and `health` are answered before the service starts, and this \
             one was not"
                .to_owned(),
        )),
    }
}

/// The operator tasks.
///
/// No background work exists beside them: openEHR commits are synchronous by
/// design, so a caller told 201 can read the version back immediately.
#[must_use]
pub fn tasks() -> Tasks {
    let mut tasks = Tasks::default();
    tasks.register(crate::tasks::Checkpoint);
    tasks.register(crate::tasks::Verify);
    tasks
}

/// Route tables, kept out of [`routes`] so the controller modules own their
/// own paths.
mod controllers_routes {
    use axa::routes::Routes;

    pub fn metadata() -> Routes {
        crate::controllers::metadata::routes()
    }
    pub fn ehr() -> Routes {
        crate::controllers::ehr::routes()
    }
    pub fn ehr_status() -> Routes {
        crate::controllers::ehr_status::routes()
    }
    pub fn versioned_ehr_status() -> Routes {
        crate::controllers::ehr_status::versioned_routes()
    }
    pub fn versioned_ehr_status_versions() -> Routes {
        crate::controllers::versioned::ehr_status_routes()
    }
    pub fn versioned_composition() -> Routes {
        crate::controllers::versioned::composition_routes()
    }
    pub fn composition() -> Routes {
        crate::controllers::composition::routes()
    }
    pub fn contribution() -> Routes {
        crate::controllers::contribution::routes()
    }
    pub fn query() -> Routes {
        crate::controllers::query::routes()
    }
    pub fn template() -> Routes {
        crate::controllers::template::routes()
    }
}

/// Puts an already-built verifier, access log, and store into the shared
/// state `prepare` installs before any request is served.
///
/// Split out from [`prepare`] so the installation itself — the part
/// with a consequence if it silently did nothing — can be tested without
/// going through the three environment variables `prepare` reads first.
/// This crate forbids `unsafe_code`, and `std::env::set_var` has required
/// `unsafe` since Rust's 2024 edition, so a test cannot drive `prepare`
/// through its real entry point at all; it can drive this.
fn install(ctx: &AppContext, verifier: PasetoVerifier, access_log: AccessLog, store: SqliteStore) {
    ctx.shared_store
        .insert::<SharedVerifier>(Arc::new(verifier));
    ctx.shared_store
        .insert::<SharedAccessLog>(Arc::new(access_log));
    ctx.shared_store
        .insert::<SharedOpenehrStore>(Arc::new(Mutex::new(store)));
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{
        Command, SharedAccessLog, SharedOpenehrStore, SharedVerifier, app_name, app_version,
        defaults, execute, install, prepare, router, routes, service_routes, with_rate_limit,
    };
    use crate::access::AccessLog;
    use crate::auth::PasetoVerifier;
    use openehr_sqlite::SqliteStore;
    use openehr_store::Store as _;
    use pasetors::{
        keys::{AsymmetricKeyPair, Generate as _},
        paserk::FormatAsPaserk as _,
        version4::V4,
    };

    /// `install` — the part of `prepare` with a consequence if it silently
    /// did nothing — actually puts the verifier, the access log, and the
    /// store into `ctx.shared_store`.
    ///
    /// This is the fail-closed startup path the module doc calls out by name:
    /// a service that started without a working verifier would serve an
    /// entire EHR to anyone who asked, with a green health check and no
    /// symptom (`db:PR12.16`). Nothing previously exercised this — `tests/
    /// http.rs` builds its router against a `ctx` it populates by hand,
    /// bypassing `prepare` (and now `install`) entirely — so a version
    /// that did nothing at all would fail no test in this crate (`lib:A-09`).
    #[test]
    fn install_puts_the_verifier_access_log_and_store_into_shared_state() {
        let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
        let mut paserk = String::new();
        pair.public.fmt(&mut paserk).expect("PASERK");
        let verifier = PasetoVerifier::new(&paserk, None, None, None).expect("verifier");
        let access_log = AccessLog::off();
        let mut store = SqliteStore::in_memory().expect("in-memory store");
        store.install().expect("install");

        let ctx = axa::AppContext::for_test(()).expect("test context");
        assert!(ctx.shared_store.get::<SharedVerifier>().is_none());
        assert!(ctx.shared_store.get::<SharedAccessLog>().is_none());
        assert!(ctx.shared_store.get::<SharedOpenehrStore>().is_none());

        install(&ctx, verifier, access_log, store);

        assert!(
            ctx.shared_store.get::<SharedVerifier>().is_some(),
            "install did not install a verifier"
        );
        assert!(
            ctx.shared_store.get::<SharedAccessLog>().is_some(),
            "install did not install an access log"
        );
        assert!(
            ctx.shared_store.get::<SharedOpenehrStore>().is_some(),
            "install did not open the store"
        );
    }

    /// `W-23`: `run` answers these two before anything is opened. If one ever
    /// came through, exiting 0 would report a check nobody made.
    #[tokio::test]
    async fn a_command_that_was_not_answered_is_not_a_success() {
        let ctx = axa::AppContext::for_test(()).expect("test context");
        let health = Command::Health {
            ready: false,
            port: None,
        };
        for command in [Command::Check, health] {
            let error = execute(command, &ctx).await.expect_err("not answered");
            assert!(error.to_string().contains("this one was not"), "{error}");
        }
    }

    /// The name and version strings are what they claim to be, not a
    /// constant left over from a mutation.
    #[test]
    fn the_app_names_and_versions_itself() {
        assert_eq!(app_name(), "openehr_axa", "CARGO_CRATE_NAME changed?");
        assert!(app_version().contains(env!("CARGO_PKG_VERSION")));
    }

    /// The rate limiter answers `429` once `RATE_LIMIT_BURST` requests have
    /// arrived faster than the quota replenishes, and not before — checked
    /// directly against `after_routes`, since `tests/http.rs`'s own fixture
    /// builds its router through `AppRoutes::to_router` alone and never calls
    /// this hook (the same gap `install`'s own test above exists to close
    /// for `prepare`; a limiter wired up wrong, or not at all, would fail
    /// no other test in this crate).
    #[tokio::test]
    async fn the_rate_limiter_answers_429_only_after_the_burst_is_spent() {
        use axum::{
            Router,
            body::Body,
            http::{Request, StatusCode},
            routing::get,
        };
        use tower::ServiceExt as _;

        let base = Router::new().route("/x", get(|| async { "ok" }));
        let router = with_rate_limit(base).expect("with_rate_limit");

        for n in 0..super::RATE_LIMIT_BURST {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/x")
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("infallible");
            assert_eq!(
                response.status(),
                StatusCode::OK,
                "request {n} inside the burst was limited early"
            );
        }

        // Past the burst, at one request a second rather than the default 25: the
        // default earns another every 40 ms, so a loop slower than that was
        // never refused and this failed on a loaded machine.
        let limit = one_a_second(3);
        let base = Router::new().route("/x", get(|| async { "ok" }));
        let router = super::with_rate_limit_config(base, limit).expect("with_rate_limit_config");
        let refused = first_refusal(&router, "/x").await;
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    /// A limit no test machine is slow enough to outrun.
    fn one_a_second(burst: u32) -> super::RateLimit {
        super::RateLimit {
            per_second: std::num::NonZeroU32::MIN,
            burst: std::num::NonZeroU32::new(burst).expect("not zero"),
        }
    }

    /// Sends requests until one is not served, and returns that response.
    async fn first_refusal(router: &axum::Router, uri: &str) -> axum::response::Response {
        use tower::ServiceExt as _;

        for _ in 0..100 {
            let request = axum::http::Request::builder()
                .uri(uri)
                .body(axum::body::Body::empty())
                .expect("request");
            let response = router.clone().oneshot(request).await.expect("infallible");
            if response.status() == axum::http::StatusCode::TOO_MANY_REQUESTS {
                return response;
            }
        }
        panic!("100 requests at one a second were never limited");
    }

    /// The defaults are the ones the Loco configuration carried, stated once in
    /// code: the port a proxy already points at, the 8 MB body limit, and no
    /// database of Axa's.
    #[test]
    fn the_defaults_are_the_ports_and_limits_the_service_always_had() {
        let d = defaults();
        assert_eq!(d.database, "");
        assert_eq!(d.port, 5150);
        assert_eq!(d.body_limit, 8 * axa::config::MB);
        assert_eq!(d.request_timeout_seconds, Some(10));
    }

    /// The clinical routes are mounted without the health endpoints, and the
    /// service's routes add them: a status-code test must not also be a test
    /// of `/_health`.
    #[test]
    fn the_service_adds_health_routes_to_the_clinical_ones() {
        let clinical = routes().mounted();
        let served = service_routes().mounted();
        assert!(clinical.iter().all(|(_, path)| !path.contains("_health")));
        assert!(served.iter().any(|(_, path)| path.contains("_health")));
        for route in &clinical {
            assert!(served.contains(route), "{route:?} is not served");
        }
        assert!(clinical.len() >= 10, "the clinical routes were not mounted");
    }

    /// With no verification key configured, startup is refused — the
    /// fail-closed path (`db:PR12.16`) — and nothing is installed.
    #[test]
    fn startup_is_refused_when_no_verification_key_is_configured() {
        if std::env::var(crate::auth::KEYS_VAR).is_ok() {
            return; // the operator's own environment names a key; not this test's to unset
        }
        let ctx = axa::AppContext::for_test(()).expect("test context");
        assert!(prepare(&ctx).is_err());
        assert!(ctx.shared_store.get::<SharedOpenehrStore>().is_none());
    }

    /// The finished router answers its health check, a clinical limiter refusal
    /// carries the request id (layered *inside* Axa's standard middleware), and
    /// `/_health/live` stays `200 OK` even after the clinical burst is spent
    /// (`db:O10.21`).
    #[tokio::test]
    async fn the_limiters_refusal_carries_the_standard_middlewares_request_id() {
        use axum::{
            body::Body,
            http::{Request, StatusCode},
        };
        use tower::ServiceExt as _;

        let ctx = axa::AppContext::for_test(()).expect("test context");
        ctx.shared_store.insert(one_a_second(1));
        let app = router(&ctx).expect("router");
        let get = |uri: &str| {
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("request")
        };

        let live = app
            .clone()
            .oneshot(get("/_health/live"))
            .await
            .expect("infallible");
        assert_eq!(live.status(), StatusCode::OK);

        let refused = first_refusal(&app, "/openehr/v1/metadata").await;
        assert!(
            refused.headers().contains_key("x-request-id"),
            "the 429 has no request id: the limiter sits outside the standard middleware"
        );

        // Health probes must not be starved by an exhausted clinical quota.
        let still_live = app
            .clone()
            .oneshot(get("/_health/live"))
            .await
            .expect("infallible");
        assert_eq!(
            still_live.status(),
            StatusCode::OK,
            "/_health/live was starved by the clinical rate limiter"
        );
    }

    #[test]
    fn configured_path_refuses_empty_and_memory_paths() {
        use super::configured_path_from;
        use std::ffi::OsString;

        let only = |v: Option<OsString>| move |_: &str| v.clone();
        assert_eq!(
            configured_path_from(&only(None)),
            Ok(std::path::PathBuf::from("openehr.sqlite3"))
        );
        assert_eq!(
            configured_path_from(&only(Some("/tmp/a.sqlite3".into()))),
            Ok(std::path::PathBuf::from("/tmp/a.sqlite3"))
        );
        for bad in [
            "",
            "   ",
            ":memory:",
            " :MEMORY: ",
            "file:",
            "file::memory:",
            "file:%3Amemory%3A",
            "file:audit?mode=memory",
            " File:db.sqlite ",
        ] {
            let err = configured_path_from(&only(Some(bad.into()))).expect_err(bad);
            assert!(err.contains("OPENEHR_SQLITE_PATH"), "{err}");
            assert!(
                super::open_store_at(std::path::Path::new(bad)).is_err(),
                "{bad}"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt as _;
            let invalid = OsString::from_vec(vec![0x66, 0xff, 0x6f]);
            let err = configured_path_from(&only(Some(invalid))).expect_err("non-unicode");
            assert!(err.contains("not valid Unicode"), "{err}");
        }
    }

    #[test]
    fn open_store_at_refuses_a_directory_and_read_only_defaults_when_path_omitted() {
        assert!(super::open_store_at(&std::env::temp_dir()).is_err());
        if std::env::var_os("OPENEHR_SQLITE_PATH").is_none() {
            assert!(super::open_store_read_only(None).is_err());
        }
    }

    #[test]
    fn with_rate_limit_config_refuses_a_period_that_truncates_to_zero() {
        use std::num::NonZeroU32;
        let limit = super::RateLimit {
            burst: NonZeroU32::MIN,
            per_second: NonZeroU32::MAX,
        };
        let err = super::with_rate_limit_config(axum::Router::new(), limit)
            .expect_err("zero-nanosecond period");
        assert!(err.to_string().contains("rate limiter"), "{err}");
    }

    #[test]
    fn rate_limit_settings_default_override_and_refuse_invalid_values() {
        use super::{RATE_LIMIT_BURST_VAR, RATE_LIMIT_PER_SECOND_VAR, RateLimit};
        use std::ffi::OsString;

        let map = |pairs: Vec<(&'static str, OsString)>| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.clone())
            }
        };

        assert_eq!(
            RateLimit::from_lookup(&map(vec![])).expect("defaults"),
            RateLimit::default()
        );
        let custom = RateLimit::from_lookup(&map(vec![
            (RATE_LIMIT_BURST_VAR, "100".into()),
            (RATE_LIMIT_PER_SECOND_VAR, "40".into()),
        ]))
        .expect("overrides");
        assert_eq!(custom.burst.get(), 100);
        assert_eq!(custom.per_second.get(), 40);

        for (var, bad) in [
            (RATE_LIMIT_BURST_VAR, "0"),
            (RATE_LIMIT_BURST_VAR, "not-a-number"),
            (RATE_LIMIT_PER_SECOND_VAR, "0"),
            (RATE_LIMIT_PER_SECOND_VAR, "2000000000"),
        ] {
            let err = RateLimit::from_lookup(&map(vec![(var, bad.into())])).expect_err(bad);
            assert!(err.contains(var), "{err}");
        }
    }
}
