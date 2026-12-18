//! Checks for the `measure` command.

use std::path::{Path, PathBuf};
use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("hybridkit-cli-measure-{name}"))
}

fn write_iso(path: &Path) {
    let mut bytes = vec![0u8; 2048 * 20];
    bytes[0x8000] = 1;
    bytes[0x8001..0x8006].copy_from_slice(b"CD001");
    bytes[0x8006] = 1;
    std::fs::write(path, bytes).expect("write test ISO");
}

#[test]
fn an_iso_is_measured() {
    let path = temp_file("measure.iso");
    write_iso(&path);

    let output = run(&["measure", path.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("measure "), "stdout: {stdout}");
    assert!(stdout.contains("kind: ISO 9660 image"), "stdout: {stdout}");
    assert!(stdout.contains("file size:"), "stdout: {stdout}");
    assert!(stdout.contains("editions: 0"), "stdout: {stdout}");

    let _ = std::fs::remove_file(path);
}

#[test]
fn a_missing_file_exits_with_code_3() {
    let output = run(&["measure", "C:/this/image/does/not/exist.iso"]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(stderr.contains("cannot open"), "stderr: {stderr}");
}

#[test]
fn a_file_that_is_not_an_image_exits_with_code_3() {
    let path = temp_file("plain.txt");
    std::fs::write(&path, b"hello").unwrap();

    let output = run(&["measure", path.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(stderr.contains("not an ISO, WIM or ESD"), "stderr: {stderr}");

    let _ = std::fs::remove_file(path);
}

#[test]
fn bad_usage_exits_with_code_2() {
    assert_eq!(run(&["measure"]).status.code(), Some(2));
    assert_eq!(run(&["measure", "one.iso", "two.iso"]).status.code(), Some(2));
}
