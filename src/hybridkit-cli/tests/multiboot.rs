//! Checks for the `multiboot` command.

use std::path::{Path, PathBuf};
use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybridkit-cli-multiboot-{name}"));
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

fn make_plan(dir: &Path, iso: &Path, multiboot: &str) -> PathBuf {
    let plan = dir.join("plan.json");
    let output = run(&[
        "wizard",
        "--image",
        iso.to_str().unwrap(),
        "--preset",
        "safe",
        "--out",
        plan.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "wizard failed");
    let text = std::fs::read_to_string(&plan).unwrap();
    assert!(text.contains("\"multiboot\": null"), "plan has no multiboot field");
    std::fs::write(&plan, text.replace("\"multiboot\": null", multiboot)).unwrap();
    plan
}

#[test]
fn a_plan_without_multiboot_exits_with_code_3_and_writes_nothing() {
    let dir = temp_dir("none");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = dir.join("plan.json");
    let output = run(&[
        "wizard",
        "--image",
        iso.to_str().unwrap(),
        "--preset",
        "safe",
        "--out",
        plan.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    let out = dir.join("out");

    let output = run(&[
        "multiboot",
        plan.to_str().unwrap(),
        out.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(stderr.contains("no multiboot section"), "stderr: {stderr}");
    assert!(!out.exists(), "no folder without a multiboot section");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_multiboot_plan_writes_the_lines_file() {
    let dir = temp_dir("lines");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(
        &dir,
        &iso,
        "\"multiboot\": {\"mode\": \"combined\", \"sources\": [\"win10_1903_22H2\", \"win11_24H2_26H2\"]}",
    );
    let out = dir.join("out");

    let output = run(&[
        "multiboot",
        plan.to_str().unwrap(),
        out.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("mode: combined"), "stdout: {stdout}");
    assert!(stdout.contains("Windows 11 24H2 to 26H2"), "stdout: {stdout}");
    assert!(stdout.contains("does not write a disk or an ISO"), "stdout: {stdout}");
    assert!(stdout.contains("Multiboot folder:"), "stdout: {stdout}");

    let text = std::fs::read_to_string(out.join("multiboot.txt")).expect("multiboot.txt");
    assert!(text.contains("mode: combined"), "{text}");
    assert!(text.contains("win10_1903_22H2"), "{text}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_default_folder_sits_beside_the_plan() {
    let dir = temp_dir("default");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(
        &dir,
        &iso,
        "\"multiboot\": {\"mode\": \"separate\", \"sources\": [\"win10_1903_22H2\"]}",
    );

    let output = run(&["multiboot", plan.to_str().unwrap()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(dir.join("plan.multiboot/multiboot.txt").is_file());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unknown_source_is_refused_with_code_3() {
    let dir = temp_dir("badsource");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(
        &dir,
        &iso,
        "\"multiboot\": {\"mode\": \"separate\", \"sources\": [\"win95\"]}",
    );
    let out = dir.join("out");

    let output = run(&[
        "multiboot",
        plan.to_str().unwrap(),
        out.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("multiboot source not in the config tree: win95"),
        "stderr: {stderr}"
    );
    assert!(!out.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bad_usage_exits_with_code_2() {
    assert_eq!(run(&["multiboot"]).status.code(), Some(2));
    assert_eq!(
        run(&["multiboot", "plan.json", "out", "extra"]).status.code(),
        Some(2)
    );
}
