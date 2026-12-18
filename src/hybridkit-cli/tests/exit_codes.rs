//! Exit-code checks for hybridkit-cli.
//!
//! These run the built binary, so they check the real process exit code.

use std::process::Command;

fn run(args: &[&str]) -> std::process::ExitStatus {
    Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
        .status
}

#[test]
fn unknown_command_exits_non_zero() {
    let status = run(&["not-a-command"]);
    assert!(!status.success(), "unknown command exited with 0");
}

#[test]
fn missing_argument_exits_non_zero() {
    let status = run(&["plan"]);
    assert!(!status.success(), "missing argument exited with 0");
}
