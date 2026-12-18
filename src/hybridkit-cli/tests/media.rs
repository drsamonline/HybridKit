//! Checks for the `media` command.

use std::path::{Path, PathBuf};
use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybridkit-cli-media-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("make temp dir");
    dir
}

fn write_iso(path: &Path) {
    let mut bytes = vec![0u8; 2048 * 20];
    bytes[0x8000] = 1;
    bytes[0x8001..0x8006].copy_from_slice(b"CD001");
    bytes[0x8006] = 1;
    std::fs::write(path, bytes).expect("write test ISO");
}

fn make_plan(dir: &Path, preset: &str, iso: &Path, extra: &[&str]) -> PathBuf {
    let plan = dir.join("plan.json");
    let mut args = vec![
        "wizard",
        "--image",
        iso.to_str().unwrap(),
        "--preset",
        preset,
        "--out",
        plan.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(0), "wizard failed");
    plan
}

#[test]
fn no_plan_lists_the_boot_extra_catalog() {
    let output = run(&["media"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("boot extras (3)"), "stdout: {stdout}");
    assert!(stdout.contains("win10pe"), "stdout: {stdout}");
    assert!(stdout.contains("win7pe"), "stdout: {stdout}");
    assert!(stdout.contains("Boot media folder:"), "stdout: {stdout}");
}

#[test]
fn a_plan_reports_a_found_and_a_missing_file() {
    let dir = temp_dir("found");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso, &["--extras", "win10pe, puppy"]);
    let media = dir.join("bootmedia");
    std::fs::create_dir_all(&media).unwrap();
    std::fs::write(media.join("WPE64.iso"), b"x").unwrap();

    let output = run(&[
        "media",
        plan.to_str().unwrap(),
        media.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("boot extras (2)"), "stdout: {stdout}");
    assert!(stdout.contains("file: found at"), "stdout: {stdout}");
    assert!(stdout.contains("file: not found in"), "stdout: {stdout}");
    assert!(
        stdout.contains("does not copy, download or change"),
        "stdout: {stdout}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_plan_without_extras_says_none() {
    let dir = temp_dir("none");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso, &[]);

    let output = run(&["media", plan.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("none in the plan"), "stdout: {stdout}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_t5_plan_is_refused_with_code_7() {
    let dir = temp_dir("t5");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso, &[]);
    let text = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(&plan, text.replace("\"T0\"", "\"T5\"")).unwrap();

    let output = run(&["media", plan.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(7), "stderr: {stderr}");
    assert!(stderr.contains("T5"), "stderr: {stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_plan_exits_with_code_3() {
    assert_eq!(
        run(&["media", "C:/this/plan/does/not/exist.json"]).status.code(),
        Some(3)
    );
}

#[test]
fn too_many_arguments_exit_with_code_2() {
    assert_eq!(
        run(&["media", "plan.json", "bootmedia", "extra"]).status.code(),
        Some(2)
    );
}
