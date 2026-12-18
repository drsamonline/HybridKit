//! Checks for the `test` command.

use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

#[test]
fn the_internal_checks_pass_on_the_repo_config() {
    let output = run(&["test"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("internal checks"), "stdout: {stdout}");
    assert!(stdout.contains("ok   presets:"), "stdout: {stdout}");
    assert!(stdout.contains("ok   refusal rules:"), "stdout: {stdout}");
    assert!(stdout.contains("ok   WinRust hash:"), "stdout: {stdout}");
    assert!(stdout.contains("0 failed"), "stdout: {stdout}");
    assert!(!stdout.contains("FAIL"), "stdout: {stdout}");
}

#[test]
fn extra_arguments_exit_with_code_2() {
    assert_eq!(run(&["test", "extra"]).status.code(), Some(2));
}

#[test]
fn doctor_reports_host_and_toolchain_status() {
    let output = run(&["doctor"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("config:"), "stdout: {stdout}");
    assert!(stdout.contains("dism:"), "stdout: {stdout}");
    assert!(stdout.contains("msvc:"), "stdout: {stdout}");
    assert!(stdout.contains("windows sdk:"), "stdout: {stdout}");
}
