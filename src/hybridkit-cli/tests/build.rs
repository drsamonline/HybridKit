//! Checks for the `build` command, with synthetic images and plans.

use std::path::{Path, PathBuf};
use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybridkit-cli-build-{name}"));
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

/// Make a plan with the wizard flags.
fn make_plan(dir: &Path, preset: &str, image: &Path) -> PathBuf {
    make_plan_with(dir, preset, image, &[])
}

fn make_plan_with(dir: &Path, preset: &str, image: &Path, extra: &[&str]) -> PathBuf {
    let plan = dir.join("plan.json");
    let mut args = vec![
        "wizard",
        "--image",
        image.to_str().unwrap(),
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
fn wizard_then_build_applies_the_plan() {
    let dir = temp_dir("flow");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso);
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(0), "stderr: {stderr}");
    assert!(stdout.contains("Steps:"), "stdout: {stdout}");
    assert!(stdout.contains("probe-image"), "stdout: {stdout}");
    assert!(stdout.contains("registry-tweaks"), "stdout: {stdout}");
    assert!(stdout.contains("Build folder:"), "stdout: {stdout}");
    assert!(stdout.contains("does not mount or change the image"), "stdout: {stdout}");

    assert!(out.join("firstboot/tweaks.reg").is_file());
    assert!(out.join("firstboot/deep-removal.txt").is_file());
    assert!(out.join("firstboot/rust-tools.txt").is_file());
    assert!(out.join("firstboot/install-rust-tools.ps1").is_file());

    let manifest = std::fs::read_to_string(out.join("build-manifest.json")).expect("manifest");
    for piece in [
        "\"profile\": \"lean\"",
        "\"preset\": \"safe\"",
        "\"image_kind\": \"iso\"",
        "\"deep_tier\": \"T0\"",
        "\"action\": \"probe-image\"",
        "firstboot/tweaks.reg",
    ] {
        assert!(manifest.contains(piece), "manifest has no {piece}: {manifest}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_default_build_folder_sits_beside_the_plan() {
    let dir = temp_dir("defaultout");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso);

    let output = run(&["build", plan.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(dir.join("plan.build/build-manifest.json").is_file());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_t5_plan_is_refused_with_code_7_and_nothing_is_built() {
    let dir = temp_dir("t5");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso);
    let text = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(&plan, text.replace("\"T0\"", "\"T5\"")).unwrap();
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(7), "stderr: {stderr}");
    assert!(stderr.contains("T5"), "stderr: {stderr}");
    assert!(!out.exists(), "no build folder on a refusal");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unknown_id_is_refused_with_code_3_and_nothing_is_built() {
    let dir = temp_dir("badid");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso);
    let text = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(&plan, text.replace("\"ripgrep\"", "\"not-a-tool\"")).unwrap();
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("Rust tool not in the config tree: not-a-tool"),
        "stderr: {stderr}"
    );
    assert!(!out.exists(), "no build folder on a refusal");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_image_is_refused_with_code_3() {
    let dir = temp_dir("noimage");
    let missing = dir.join("no-such.iso");
    let plan = make_plan(&dir, "safe", &missing);
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(stderr.contains("cannot open"), "stderr: {stderr}");
    assert!(!out.exists(), "no build folder without an image");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn debloat_items_are_staged_when_the_plan_names_them() {
    let dir = temp_dir("debloat");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso);
    let text = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(
        &plan,
        text.replace("\"debloat\": []", "\"debloat\": [\"Microsoft.BingWeather\"]"),
    )
    .unwrap();
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    let debloat = std::fs::read_to_string(out.join("firstboot/debloat.txt")).expect("debloat");
    assert_eq!(debloat, "Microsoft.BingWeather\n");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wizard_debloat_choices_reach_the_build_folder() {
    let dir = temp_dir("wizarddebloat");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan_with(&dir, "safe", &iso, &["--debloat", "apps, services"]);
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    let debloat = std::fs::read_to_string(out.join("firstboot/debloat.txt")).expect("debloat");
    assert!(debloat.contains("Microsoft.BingWeather\n"), "debloat: {debloat}");
    assert!(debloat.contains("DiagTrack\n"), "debloat: {debloat}");
    let manifest = std::fs::read_to_string(out.join("build-manifest.json")).expect("manifest");
    assert!(manifest.contains("firstboot/debloat.txt"), "manifest: {manifest}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_plan_without_rust_tools_writes_no_tool_list() {
    let dir = temp_dir("norust");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan_with(&dir, "safe", &iso, &["--rust", "none"]);
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    assert!(stdout.contains("skipped: no Rust tools in the plan"), "stdout: {stdout}");
    assert!(!out.join("firstboot/rust-tools.txt").exists());
    assert!(!out.join("firstboot/install-rust-tools.ps1").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reset_base_after_t3_is_refused_with_code_7_and_nothing_is_built() {
    let dir = temp_dir("resetbase");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    // `unsafe-lab` is T4, and reset_base is false there.
    let plan = make_plan(&dir, "unsafe-lab", &iso);
    let text = std::fs::read_to_string(&plan).unwrap();
    let text = text.replace("\"reset_base\": false", "\"reset_base\": true");
    assert!(text.contains("\"reset_base\": true"), "plan has no reset_base field");
    std::fs::write(&plan, text).unwrap();
    let out = dir.join("out");

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(7), "stderr: {stderr}");
    assert!(stderr.contains("ResetBase"), "stderr: {stderr}");
    assert!(!out.exists(), "no build folder on a refusal");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unwritable_build_folder_exits_with_code_1() {
    let dir = temp_dir("writefail");
    let iso = dir.join("win10.iso");
    write_iso(&iso);
    let plan = make_plan(&dir, "safe", &iso);
    // A file where the build folder should go blocks the build.
    let out = dir.join("out");
    std::fs::write(&out, "not a folder").unwrap();

    let output = run(&["build", plan.to_str().unwrap(), out.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(stderr.contains("cannot write"), "stderr: {stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_plan_file_exits_with_code_3() {
    let output = run(&["build", "C:/this/plan/does/not/exist.json"]);

    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn a_broken_plan_file_exits_with_code_3() {
    let dir = temp_dir("broken");
    let plan = dir.join("plan.json");
    std::fs::write(&plan, "not json").unwrap();

    let output = run(&["build", plan.to_str().unwrap(), dir.join("out").to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(stderr.contains("not valid JSON"), "stderr: {stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bad_usage_exits_with_code_2() {
    let output = run(&["build"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr.contains("Usage: hybridkit-cli build <plan.json> [build-dir]"),
        "stderr: {stderr}"
    );
    assert_eq!(
        run(&["build", "plan.json", "out", "extra"]).status.code(),
        Some(2)
    );
}

#[test]
fn lean_profile_never_disables_defender_and_extreme_overrides_ui_tweaks() {
    let dir = temp_dir("profilesafety");
    let iso = dir.join("win10.iso");
    write_iso(&iso);

    let safe_plan = make_plan(&dir, "laptop", &iso);
    let safe_out = dir.join("safe-out");
    let output = run(&["build", safe_plan.to_str().unwrap(), safe_out.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    let reg = std::fs::read_to_string(safe_out.join("firstboot/tweaks.reg")).unwrap();
    assert!(!reg.contains("WinDefend"), "lean/laptop must not disable Defender");
    assert!(!reg.contains("wuauserv"), "lean/laptop must not disable Update");
    assert!(reg.contains("\"NtfsDisableLastAccessUpdate\"=dword:80000003"));
    assert!(safe_out.join("firstboot/apply-firstboot.ps1").is_file());
    assert!(safe_out.join("firstboot/apply-firstboot.cmd").is_file());
    assert!(safe_out.join("firstboot/dism-offline-commands.txt").is_file());
    assert!(safe_out.join("firstboot/README-BUILD.txt").is_file());

    let verify = run(&[
        "build",
        safe_plan.to_str().unwrap(),
        safe_out.to_str().unwrap(),
        "--verify",
    ]);
    let v_stdout = String::from_utf8_lossy(&verify.stdout);
    assert_eq!(verify.status.code(), Some(0), "verify stdout: {v_stdout}");
    assert!(v_stdout.contains("Build verification"), "verify: {v_stdout}");

    let extreme_plan = make_plan(&dir, "barebone", &iso);
    let extreme_out = dir.join("extreme-out");
    let output = run(&["build", extreme_plan.to_str().unwrap(), extreme_out.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    let reg = std::fs::read_to_string(extreme_out.join("firstboot/tweaks.reg")).unwrap();
    assert!(reg.contains("\"SearchboxTaskbarMode\"=dword:00000000"));
    assert!(reg.contains("\"VisualFXSetting\"=dword:00000002"));

    let _ = std::fs::remove_dir_all(&dir);
}
