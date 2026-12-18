//! Checks for the `rust` command.

use std::path::{Path, PathBuf};
use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybridkit-cli-rust-{name}"));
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
fn no_plan_lists_the_catalog_and_winrust() {
    let output = run(&["rust"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("Rust tools ("), "stdout: {stdout}");
    assert!(stdout.contains("winrust"), "stdout: {stdout}");
    assert!(stdout.contains("SHA-256 not set"), "stdout: {stdout}");
    assert!(stdout.contains("rust <plan.json> --install"), "stdout: {stdout}");
}

#[test]
fn a_plan_lists_its_rust_tools() {
    let dir = temp_dir("plan");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso, &[]);

    let output = run(&["rust", plan.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("rust tools ("), "stdout: {stdout}");
    assert!(stdout.contains("ripgrep"), "stdout: {stdout}");
}

#[test]
fn a_plan_without_rust_tools_says_disabled() {
    let dir = temp_dir("norust");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso, &["--rust", "none"]);

    let output = run(&["rust", plan.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("rust: disabled"), "stdout: {stdout}");
}

#[test]
fn a_t5_plan_is_refused_with_code_7() {
    let dir = temp_dir("t5");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso, &[]);
    let text = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(&plan, text.replace("\"T0\"", "\"T5\"")).unwrap();

    let output = run(&["rust", plan.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(7), "stderr: {stderr}");
    assert!(stderr.contains("T5"), "stderr: {stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_plan_exits_with_code_3() {
    let output = run(&["rust", "C:/this/plan/does/not/exist.json"]);

    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn a_plan_previews_the_install_steps_without_running_them() {
    let dir = temp_dir("preview");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso, &[]);

    let output = run(&["rust", plan.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("install steps ("), "stdout: {stdout}");
    assert!(
        stdout.contains("run `winget install --id"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("Nothing was run."), "stdout: {stdout}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Make a plan whose Rust tools are only `winrust`, so `--install` runs no
/// installer program.
fn winrust_only_plan(dir: &Path, iso: &Path) -> PathBuf {
    let plan = make_plan(dir, "safe", iso, &[]);
    let text = std::fs::read_to_string(&plan).unwrap();
    let start = text.find("\"tools\": [").expect("plan has a tools list");
    let end = text[start..].find(']').expect("tools list ends") + start + 1;
    let mut text = format!(
        "{}\"tools\": [\n      \"winrust\"\n    ]{}",
        &text[..start],
        &text[end..]
    );
    text = text.replace("\"enabled\": false", "\"enabled\": true");
    std::fs::write(&plan, text).unwrap();
    plan
}

/// Copy the repo config tree to a folder, so a test can change one value.
fn copied_config(dir: &Path) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    std::fs::create_dir_all(dir).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
    }
}

fn run_with_config(config_dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .env("HYBRIDKIT_CONFIG", config_dir)
        .output()
        .expect("failed to run hybridkit-cli")
}

#[test]
fn install_runs_only_the_manual_step_for_a_github_tool() {
    let dir = temp_dir("manual");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = winrust_only_plan(&dir, &iso);

    let output = run(&["rust", plan.to_str().unwrap(), "--install"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(0), "stderr: {stderr}");
    assert!(
        stdout.contains("WinRust SHA-256: not checked"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("manual step:"), "stdout: {stdout}");
    assert!(stdout.contains("download the release asset"), "stdout: {stdout}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_known_winrust_hash_is_checked_before_install() {
    // SHA-256 of the bytes `abc`.
    const ABC_HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let dir = temp_dir("hash");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = winrust_only_plan(&dir, &iso);
    let file = dir.join("WinRust.zip");
    std::fs::write(&file, b"abc").unwrap();

    let config = dir.join("config");
    copied_config(&config);
    let tools = config.join("rust-tools.json");
    let text = std::fs::read_to_string(&tools).unwrap();

    // Wrong hash: refused with code 7, nothing run.
    std::fs::write(
        &tools,
        text.replace(
            "\"id\": \"winrust\",",
            &format!("\"id\": \"winrust\", \"sha256\": \"{}\",", "0".repeat(64)),
        ),
    )
    .unwrap();
    let output = run_with_config(
        &config,
        &[
            "rust",
            plan.to_str().unwrap(),
            "--install",
            "--winrust",
            file.to_str().unwrap(),
        ],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(7), "stderr: {stderr}");
    assert!(
        stderr.contains("Refused: WinRust SHA-256 does not match"),
        "stderr: {stderr}"
    );

    // Right hash: check passes and the manual step is shown.
    std::fs::write(
        &tools,
        text.replace(
            "\"id\": \"winrust\",",
            &format!("\"id\": \"winrust\", \"sha256\": \"{ABC_HASH}\","),
        ),
    )
    .unwrap();
    let output = run_with_config(
        &config,
        &[
            "rust",
            plan.to_str().unwrap(),
            "--install",
            "--winrust",
            file.to_str().unwrap(),
        ],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("WinRust SHA-256: match"), "stdout: {stdout}");

    // Missing file with a known hash: bad input, code 3.
    let missing = dir.join("no-such-WinRust.zip");
    let output = run_with_config(
        &config,
        &[
            "rust",
            plan.to_str().unwrap(),
            "--install",
            "--winrust",
            missing.to_str().unwrap(),
        ],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(stderr.contains("cannot read"), "stderr: {stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bad_flags_and_arguments_exit_with_code_2() {
    let output = run(&["rust", "--bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("unknown flag: --bogus"),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    assert_eq!(run(&["rust", "--install"]).status.code(), Some(2));
    assert_eq!(
        run(&["rust", "plan.json", "--winrust"]).status.code(),
        Some(2)
    );
    assert_eq!(run(&["rust", "plan.json", "extra"]).status.code(), Some(2));
}
