//! Checks for the `shell` command. None of these passes `--open`, so no
//! command prompt is started.

use std::path::PathBuf;
use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

#[test]
fn a_folder_is_printed_and_not_opened() {
    let dir = std::env::temp_dir().join("hybridkit-cli-shell-test");
    std::fs::create_dir_all(&dir).unwrap();

    let output = run(&["shell", dir.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(
        stdout.contains(&format!("Shell folder: {}", dir.display())),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("Not opened."), "stdout: {stdout}");
    assert!(stdout.contains("--open"), "stdout: {stdout}");
}

#[test]
fn no_folder_uses_the_config_folder() {
    let output = run(&["shell"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("Shell folder:"), "stdout: {stdout}");
    assert!(stdout.contains("config"), "stdout: {stdout}");
    assert!(stdout.contains("Not opened."), "stdout: {stdout}");
}

#[test]
fn a_missing_folder_exits_with_code_3() {
    let missing = PathBuf::from("C:/this/folder/does/not/exist");

    let output = run(&["shell", missing.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(stderr.contains("folder does not exist"), "stderr: {stderr}");
}

#[test]
fn bad_usage_exits_with_code_2() {
    assert_eq!(run(&["shell", "--bogus"]).status.code(), Some(2));
    assert_eq!(run(&["shell", "one", "two"]).status.code(), Some(2));
}
