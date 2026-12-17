//! The built binary: exit status and output for clean, finding and usage
//! cases (`FC2`).

use std::io::Write;
use std::process::{Command, Stdio};

use crate::cli::{fixture, missing};

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openehr-aql"))
}

#[test]
fn clean_input_exits_0() {
    let path = fixture("bin-good.aql", "SELECT c/uid FROM COMPOSITION c");
    let output = binary().arg("check").arg(&path).output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{}: clean\n", path.display())
    );
}

#[test]
fn a_finding_exits_1() {
    let path = fixture("bin-bad.aql", "SELECT o/uid FROM COMPOSITION c");
    let output = binary().arg("check").arg(&path).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(
        out.starts_with(&format!("{}: refused: ", path.display())),
        "{out}"
    );
}

#[test]
fn a_usage_error_and_an_unreadable_file_exit_2() {
    let output = binary().output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("usage: openehr-aql")
    );

    let output = binary().arg("check").arg(missing()).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("unreadable")
    );
}

#[test]
fn stdin_is_read_through_the_binary() {
    let mut child = binary()
        .args(["fmt", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"select c from COMPOSITION c")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"SELECT c FROM COMPOSITION c\n");
}
