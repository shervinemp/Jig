//! End-to-end tests for the `skills` binary's usability surface.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "skillbuild-cli-{}-{tag}-{unique}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_skillbuild"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn help_and_version_exit_zero() {
    let out = run_cli(&["help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("COMMANDS"));
    assert!(text.contains("init"));

    let out = run_cli(&["build", "--help"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("skillbuild build"));

    let out = run_cli(&["--version"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn init_scaffolds_a_buildable_skill() {
    let dir = temp_dir("init");
    let target = dir.join("demo-skill");
    let path = target.to_str().unwrap();

    let out = run_cli(&["init", path]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.join("SKILL.md").is_file());
    assert!(target.join("skillbuild.yaml").is_file());

    let out = run_cli(&["build", path]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target
        .join("dist")
        .join("demo-skill")
        .join("SKILL.md")
        .is_file());

    // Never overwrite an existing skill.
    let out = run_cli(&["init", path]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("refusing to overwrite"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unknown_option_is_a_usage_error() {
    let out = run_cli(&["build", "--bogus"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("E_CLI_USAGE"));
}
