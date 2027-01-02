//! Startup refuses a protection setting it cannot honour (`db:PR12.24`,
//! `db:D-30`). This runs the real binary, as a deployment does, because
//! "refuses to start" is a claim about the process: its exit status, and that
//! it never reaches the point of serving.

use pasetors::{
    keys::{AsymmetricKeyPair, Generate as _},
    paserk::FormatAsPaserk as _,
    version4::V4,
};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

fn paserk() -> String {
    let pair = AsymmetricKeyPair::<V4>::generate().expect("keypair");
    let mut out = String::new();
    pair.public.fmt(&mut out).expect("PASERK");
    out
}

/// Starts the service with `env` added and waits up to 20 s. Returns the exit
/// status and output, or `None` if it was still running (and so serving), in
/// which case it is killed.
fn start_with(env: &[(&str, std::ffi::OsString)]) -> Option<(bool, String)> {
    // One database for each start: tests run at the same time.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let db = std::env::temp_dir().join(format!(
        "openehr-axa-startup-{}-{}.sqlite3",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut command = Command::new(env!("CARGO_BIN_EXE_openehr-axa"));
    command
        .args(["start", "--port", "0"])
        .env("OPENEHR_SQLITE_PATH", &db)
        .env("OPENEHR_PASETO_PUBLIC_KEYS", paserk())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in env {
        command.env(name, value);
    }
    let mut child = command.spawn().expect("the binary runs");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().expect("wait") {
            let output = child.wait_with_output().expect("output");
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            let _ = std::fs::remove_file(&db);
            return Some((status.success(), text));
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&db);
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn an_empty_access_log_setting_refuses_startup() {
    // Every read error used to mean "auditing off".
    let (ok, out) = start_with(&[("OPENEHR_ACCESS_LOG", "".into())])
        .expect("an empty access log must refuse startup, not serve");
    assert!(!ok, "{out}");
    assert!(out.contains("OPENEHR_ACCESS_LOG"), "{out}");
}

#[cfg(unix)]
#[test]
fn a_claim_setting_that_is_not_unicode_refuses_startup() {
    use std::os::unix::ffi::OsStringExt as _;
    let (ok, out) = start_with(&[(
        "OPENEHR_PASETO_AUDIENCE",
        std::ffi::OsString::from_vec(vec![0x61, 0xff]),
    )])
    .expect("an unreadable audience must refuse startup, not serve without one");
    assert!(!ok, "{out}");
    assert!(out.contains("OPENEHR_PASETO_AUDIENCE"), "{out}");
}

#[test]
fn an_unusable_system_id_refuses_startup() {
    // It would be minted into every new identifier, and one that does not
    // parse back cannot be read again (`db:S1.22`).
    let (ok, out) = start_with(&[("OPENEHR_SYSTEM_ID", "two words".into())])
        .expect("an unusable system id must refuse startup, not serve");
    assert!(!ok, "{out}");
    assert!(out.contains("OPENEHR_SYSTEM_ID"), "{out}");
}

#[test]
fn an_access_log_that_cannot_be_appended_to_refuses_startup() {
    // A directory: configured, and impossible to write. Not "auditing off".
    let (ok, out) = start_with(&[("OPENEHR_ACCESS_LOG", std::env::temp_dir().into())])
        .expect("an unwritable access log must refuse startup, not serve");
    assert!(!ok, "{out}");
    assert!(out.contains("cannot be appended to"), "{out}");
}

#[test]
fn a_database_file_that_is_not_a_database_refuses_startup() {
    let path = std::env::temp_dir().join(format!(
        "openehr-axa-startup-{}-not-a-database",
        std::process::id()
    ));
    std::fs::write(
        &path,
        b"this is not an SQLite database, and is long enough to say so",
    )
    .expect("fixture");
    let outcome = start_with(&[("OPENEHR_SQLITE_PATH", path.clone().into())]);
    let bytes = std::fs::read(&path).expect("still there");
    let _ = std::fs::remove_file(&path);
    let (ok, out) = outcome.expect("an unreadable database must refuse startup, not serve");
    assert!(!ok, "{out}");
    assert_eq!(
        bytes, b"this is not an SQLite database, and is long enough to say so",
        "the file it refused is left as it was"
    );
}

#[cfg(unix)]
#[test]
fn a_database_path_that_is_not_unicode_refuses_startup() {
    use std::os::unix::ffi::OsStringExt as _;
    let (ok, out) = start_with(&[(
        "OPENEHR_SQLITE_PATH",
        std::ffi::OsString::from_vec(vec![0x61, 0xff]),
    )])
    .expect("an unreadable database path must refuse startup, not open another");
    assert!(!ok, "{out}");
    assert!(out.contains("OPENEHR_SQLITE_PATH"), "{out}");
}

#[test]
fn an_empty_or_memory_database_path_refuses_startup() {
    for value in [
        "",
        "   ",
        ":memory:",
        "file::memory:",
        "file:audit?mode=memory",
    ] {
        let (ok, out) = start_with(&[("OPENEHR_SQLITE_PATH", value.into())])
            .expect("an ephemeral database path must refuse startup, not serve");
        assert!(!ok, "{value:?}: {out}");
        assert!(out.contains("OPENEHR_SQLITE_PATH"), "{value:?}: {out}");
    }
}

#[test]
fn an_invalid_rate_limit_setting_refuses_startup() {
    for (var, value) in [
        ("OPENEHR_RATE_LIMIT_BURST", "0"),
        ("OPENEHR_RATE_LIMIT_PER_SECOND", "not-a-number"),
    ] {
        let (ok, out) = start_with(&[(var, value.into())])
            .expect("an invalid rate-limit setting must refuse startup, not serve");
        assert!(!ok, "{var}={value}: {out}");
        assert!(out.contains(var), "{var}={value}: {out}");
    }
}

/// Kills the child when dropped. `std::process::Child` does not, so a failed
/// assertion left a server running after the test binary had exited; mutation
/// runs, which fail this test on purpose, collected them.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        // Both fail harmlessly once the child has already been waited for.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The positive twin: correctly configured, it starts, serves, and stops
/// cleanly when asked (`SIGTERM`, which is what a container runtime sends).
/// It holds the templates it was given, and says so (`db:S1.26`).
#[cfg(unix)]
#[test]
fn a_configured_service_starts_and_stops_on_sigterm() {
    let db = std::env::temp_dir().join(format!(
        "openehr-axa-startup-{}-serving.sqlite3",
        std::process::id()
    ));
    let templates = db.with_extension("templates");
    std::fs::create_dir_all(&templates).expect("folder");
    let template = openehr_store::conformance::sample_template("visit", "Encounter");
    std::fs::write(templates.join("visit.opt"), template).expect("template");
    let mut server = Reaped(
        Command::new(env!("CARGO_BIN_EXE_openehr-axa"))
            .args(["start", "--port", "0"])
            .env("OPENEHR_SQLITE_PATH", &db)
            .env("OPENEHR_PASETO_PUBLIC_KEYS", paserk())
            .env("OPENEHR_TEMPLATES", &templates)
            .env_remove("OPENEHR_ACCESS_LOG")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the binary runs"),
    );
    // Serving once it says it is listening. The store file appearing is not
    // that: it is created before the socket is bound, and the `SIGTERM`
    // handler is installed only after, so a loaded machine could signal a
    // process that still had the default disposition and see it killed.
    let (seen, listening) = std::sync::mpsc::channel();
    let stdout = server.0.stdout.take().expect("piped");
    // Reads to the end, so the child never blocks on a full pipe.
    let reader = std::thread::spawn(move || {
        let mut all = String::new();
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains("listening") {
                let _ = seen.send(line.clone());
            }
            all.push_str(&line);
            all.push('\n');
        }
        all
    });
    let line = listening
        .recv_timeout(Duration::from_secs(60))
        .expect("it never said it was listening");
    // The handler is installed by a task spawned just after that line.
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        server.0.try_wait().expect("wait").is_none(),
        "it stopped by itself"
    );
    let address = line.split('"').nth(1).expect("a quoted address");
    let mut connection = TcpStream::connect(address).expect("it accepts");
    connection
        .write_all(b"GET /openehr/v1/metadata HTTP/1.1\r\nHost: t\r\nConnection: close\r\n\r\n")
        .expect("request");
    let mut metadata = String::new();
    connection.read_to_string(&mut metadata).expect("response");
    assert!(metadata.contains("\"checks_templates\":true"), "{metadata}");
    let killed = Command::new("kill")
        .args(["-TERM", &server.0.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(killed.success());
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = server.0.try_wait().expect("wait") {
            break status;
        }
        assert!(Instant::now() < deadline, "SIGTERM did not stop it");
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut errors = String::new();
    server
        .0
        .stderr
        .take()
        .expect("piped")
        .read_to_string(&mut errors)
        .expect("stderr");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
    let _ = std::fs::remove_dir_all(&templates);
    assert!(
        status.success(),
        "{status}: {}{}",
        reader.join().expect("reader"),
        errors
    );
}

/// Axa's own database commands have nothing to act on here, and must say so
/// rather than succeed: `db reset` is "drop everything and reapply", and an
/// operator who typed it against a clinical store has to be told it did
/// nothing, by exit status as well as text (`db:O10.14`).
#[test]
fn axas_database_commands_refuse_and_leave_the_store_alone() {
    let db = std::env::temp_dir().join(format!(
        "openehr-axa-startup-{}-db-commands.sqlite3",
        std::process::id()
    ));
    for command in [["db", "migrate"], ["db", "reset"], ["db", "truncate"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_openehr-axa"))
            .args(command)
            .env("OPENEHR_SQLITE_PATH", &db)
            .env("OPENEHR_PASETO_PUBLIC_KEYS", paserk())
            // The case that would get past Axa's own guard on destructive
            // commands: a development shell that has opted in. This service
            // must still refuse, since the store is not Axa's to drop.
            .env("APP_ENV", "development")
            .env("AXA_DESTROY_DATA", "true")
            .output()
            .expect("the binary runs");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!output.status.success(), "{command:?} succeeded: {text}");
        assert!(text.contains("no database of Axa's"), "{command:?}: {text}");
        assert!(!db.exists(), "{command:?} created the store it refused");
    }
}

/// `check` is answered before anything is opened, so it works with no store
/// and creates none.
#[test]
fn check_runs_without_opening_the_store() {
    let db = std::env::temp_dir().join(format!(
        "openehr-axa-startup-{}-check.sqlite3",
        std::process::id()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_openehr-axa"))
        .arg("check")
        .env("OPENEHR_SQLITE_PATH", &db)
        .output()
        .expect("the binary runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!db.exists(), "check created a store");
}

/// `db:S1.26`: each way a folder of templates can be wrong stops the start, and
/// the message names the file.
#[test]
fn a_template_that_cannot_be_read_refuses_startup() {
    let root = std::env::temp_dir().join(format!("openehr-axa-templates-{}", std::process::id()));
    let folder = |name: &str, files: &[(&str, String)]| {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).expect("folder");
        for (file, content) in files {
            std::fs::write(folder.join(file), content).expect("file");
        }
        folder
    };
    let sample = |id: &str| openehr_store::conformance::sample_template(id, "Encounter");
    // A template that is a folder cannot be read.
    let unreadable = folder("unreadable", &[]);
    std::fs::create_dir_all(unreadable.join("a.opt")).expect("folder");
    let wrong = [
        (root.join("absent"), "absent"),
        (
            folder("empty", &[("notes.txt", String::new())]),
            "holds no .opt file",
        ),
        (
            folder(
                "broken",
                &[("a.opt", sample("a")), ("b.OPT", "<template/>".to_owned())],
            ),
            "b.OPT",
        ),
        (
            folder(
                "twice",
                &[("a.opt", sample("same")), ("b.opt", sample("same"))],
            ),
            "b.opt: a template with the id `same` is already held",
        ),
        (unreadable, "a.opt"),
        (std::path::PathBuf::new(), "set but empty"),
    ];
    for (path, message) in wrong {
        let (started, output) = start_with(&[("OPENEHR_TEMPLATES", path.into_os_string())])
            .expect("the service refuses rather than serving");
        assert!(!started);
        assert!(output.contains("OPENEHR_TEMPLATES"), "{output}");
        assert!(output.contains(message), "{output}");
    }
    let good = folder(
        "good",
        &[
            ("a.opt", sample("a")),
            ("b.opt", sample("b")),
            ("c.txt", String::new()),
        ],
    );
    let held = openehr_axa::templates::from_lookup(&|_: &str| Some(good.clone().into_os_string()))
        .expect("readable")
        .expect("configured");
    assert_eq!(held.templates().ids().collect::<Vec<_>>(), ["a", "b"]);
    std::fs::remove_dir_all(&root).expect("removed");
}
