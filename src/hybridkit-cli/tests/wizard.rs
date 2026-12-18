//! Checks for the `wizard` command, with answers on stdin.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

fn wizard_input(input: &str, out: &Path) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .arg("wizard")
        .arg(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start wizard");

    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("write answers");

    child.wait_with_output().expect("wait for wizard")
}

fn plan_file(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("hybridkit-wizard-{name}.json"));
    let _ = std::fs::remove_file(&path);
    path
}

/// Check the written plan with the `plan` command.
fn check_plan(path: &Path, expected: &[&str]) {
    let output = run(&["plan", path.to_str().unwrap()]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "plan output: {text}");
    for piece in expected {
        assert!(text.contains(piece), "plan output has no {piece}: {text}");
    }
}

#[test]
fn enter_only_builds_a_safe_plan() {
    let path = plan_file("safe");
    // kind, path, preset, keep, rust, boot extras
    let output = wizard_input("\nG:/iso/win10.iso\n\n\n\n\n\n", &path);
    let text = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "output: {text}");
    assert!(text.contains("Plan written:"), "output: {text}");
    check_plan(&path, &["preset: safe", "profile: lean", "deep tier: T0"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn answers_shape_the_plan() {
    let path = plan_file("answers");
    // wim, path, index 2, developer, keep extra, debloat none, rust all,
    // boot extra win10pe
    let output = wizard_input(
        "wim\nC:/img/install.wim\n2\ndeveloper\nfonts, store\n\nall\nwin10pe\n",
        &path,
    );
    let text = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "output: {text}");
    check_plan(
        &path,
        &[
            "preset: developer",
            "profile: lean",
            "image: C:/img/install.wim (index 2, wim)",
            "deep tier: T2",
            "boot extras: 1",
            "keep tags:",
        ],
    );

    let _ = std::fs::remove_file(path);
}

#[test]
fn the_unsafe_lab_preset_builds_a_t4_plan() {
    let path = plan_file("lab");
    let output = wizard_input("\nG:/iso/win10.iso\nunsafe-lab\n\n\n\n\n", &path);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "output: {stdout}");
    check_plan(&path, &["preset: unsafe-lab", "deep tier: T4"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn a_bad_preset_answers_again() {
    let path = plan_file("reprompt");
    // kind, path, "nope" (refused), Enter (default safe), keep, debloat,
    // rust, extras
    let output = wizard_input("\nG:/iso/win10.iso\nnope\n\n\n\n\n\n", &path);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.contains("choose one of:"), "stderr: {stderr}");
    check_plan(&path, &["preset: safe"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn an_unknown_keep_tag_is_refused_and_nothing_is_written() {
    let path = plan_file("badtag");
    let output = wizard_input("\nG:/iso/win10.iso\n\nno-such-tag\n\n\n\n", &path);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("keep tag not in the config tree: no-such-tag"),
        "stderr: {stderr}"
    );
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn an_unknown_boot_extra_is_refused_and_nothing_is_written() {
    let path = plan_file("badextra");
    let output = wizard_input("\nG:/iso/win10.iso\n\n\n\n\nno-such-extra\n", &path);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("boot extra not in the config tree: no-such-extra"),
        "stderr: {stderr}"
    );
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn a_bad_kind_answers_again() {
    let path = plan_file("repromptkind");
    // "dvd" is refused, then iso; path, preset, keep, debloat, rust,
    // extras on Enter.
    let output = wizard_input("dvd\niso\nG:/iso/win10.iso\n\n\n\n\n\n", &path);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(0), "stderr: {stderr}");
    assert!(
        stderr.contains("choose one of: iso, wim, esd"),
        "stderr: {stderr}"
    );
    check_plan(&path, &["image: G:/iso/win10.iso (iso)", "preset: safe"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn the_wim_index_defaults_to_one() {
    let path = plan_file("indexdefault");
    // wim, path, index on Enter, preset, keep, debloat, rust, extras
    let output = wizard_input("wim\nC:/img/install.wim\n\n\n\n\n\n\n", &path);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "output: {stdout}");
    check_plan(&path, &["image: C:/img/install.wim (index 1, wim)"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn a_zero_index_is_refused_and_nothing_is_written() {
    let path = plan_file("badindex");
    let output = wizard_input("wim\nC:/img/install.wim\n0\n", &path);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("image index must be 1 or more: 0"),
        "stderr: {stderr}"
    );
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn a_rust_profile_outside_the_list_answers_again() {
    let path = plan_file("repromptrust");
    // kind, path, preset, keep, debloat, "turbo" (refused), none, extras
    let output = wizard_input("\nG:/iso/win10.iso\n\n\n\nturbo\nnone\n\n", &path);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(0), "stderr: {stderr}");
    assert!(
        stderr.contains("choose one of: none, cli, all"),
        "stderr: {stderr}"
    );
    assert!(stdout.contains("rust: disabled"), "output: {stdout}");
    check_plan(&path, &["rust: disabled"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn debloat_answers_add_groups_and_items_to_the_plan() {
    let path = plan_file("debloat");
    // kind, path, preset, keep, debloat, rust, extras
    let output = wizard_input(
        "\nG:/iso/win10.iso\n\n\nservices, Microsoft.BingWeather\n\n\n",
        &path,
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(0), "stderr: {stderr}");
    // The six services plus the one app.
    assert!(stdout.contains("debloat: 7"), "output: {stdout}");
    check_plan(&path, &["debloat: 7"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn an_unknown_debloat_item_is_refused_and_nothing_is_written() {
    let path = plan_file("baddebloat");
    let output = wizard_input(
        "\nG:/iso/win10.iso\n\n\nno-such-debloat\n\n\n",
        &path,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("debloat item not in the config tree: no-such-debloat"),
        "stderr: {stderr}"
    );
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn an_unwritable_plan_path_exits_with_code_1() {
    let path = std::env::temp_dir()
        .join("hybridkit-wizard-no-such-dir")
        .join("plan.json");
    let output = wizard_input("\nG:/iso/win10.iso\n\n\n\n\n\n", &path);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(stderr.contains("cannot write"), "stderr: {stderr}");
}

#[test]
fn a_missing_image_path_exits_with_code_3() {
    let path = plan_file("nopath");
    // kind, then an empty path, then input ends.
    let output = wizard_input("\n\n", &path);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn flags_make_a_plan_without_prompts() {
    let path = plan_file("flags");
    // No stdin at all: the command must not prompt.
    let output = run(&[
        "wizard",
        "--kind",
        "wim",
        "--image",
        "C:/img/install.wim",
        "--index",
        "3",
        "--preset",
        "developer",
        "--keep",
        "fonts, store",
        "--rust",
        "all",
        "--extras",
        "win10pe",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    check_plan(
        &path,
        &[
            "preset: developer",
            "profile: lean",
            "image: C:/img/install.wim (index 3, wim)",
            "deep tier: T2",
            "rust: enabled",
            "boot extras: 1",
            "keep tags:",
        ],
    );

    let _ = std::fs::remove_file(path);
}

#[test]
fn flags_fill_missing_values_from_defaults() {
    let path = plan_file("flagdefaults");
    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    check_plan(
        &path,
        &[
            "preset: safe",
            "profile: lean",
            "image: G:/iso/win10.iso (iso)",
            "deep tier: T0",
            "rust: enabled, 38 tools",
        ],
    );
    let text = std::fs::read_to_string(&path).expect("read the plan");
    assert!(
        text.contains("\"boot_media\": null"),
        "no boot extras were asked for"
    );

    let _ = std::fs::remove_file(path);
}

#[test]
fn flag_mode_wim_index_defaults_to_one() {
    let path = plan_file("flagindex");
    let output = run(&[
        "wizard",
        "--kind",
        "wim",
        "--image",
        "C:/img/install.wim",
        "--out",
        path.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(0));
    check_plan(&path, &["image: C:/img/install.wim (index 1, wim)"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn positional_output_still_works_with_flags() {
    let path = plan_file("flagpositional");
    let output = run(&[
        "wizard",
        path.to_str().unwrap(),
        "--image",
        "G:/iso/win10.iso",
    ]);

    assert_eq!(output.status.code(), Some(0));
    check_plan(&path, &["preset: safe"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn flag_mode_refuses_bad_values_with_code_3() {
    // Unknown preset.
    let path = plan_file("flagpreset");
    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--preset",
        "nope",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("preset not in the config tree: nope"),
        "stderr: {stderr}"
    );
    assert!(!path.exists());

    // Bad kind.
    let output = run(&[
        "wizard",
        "--kind",
        "dvd",
        "--image",
        "G:/iso/win10.iso",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("target kind must be iso, wim or esd: dvd"),
        "stderr: {stderr}"
    );

    // Bad index.
    let output = run(&[
        "wizard",
        "--kind",
        "wim",
        "--image",
        "C:/img/install.wim",
        "--index",
        "0",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("image index must be 1 or more: 0"),
        "stderr: {stderr}"
    );

    // Unknown keep tag.
    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--keep",
        "no-such-tag",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("keep tag not in the config tree: no-such-tag"),
        "stderr: {stderr}"
    );
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn flag_mode_rust_none_disables_rust() {
    let path = plan_file("flagrust");
    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--rust",
        "none",
        "--out",
        path.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(0));
    check_plan(&path, &["rust: disabled"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn flag_mode_refuses_a_bad_rust_profile_and_bad_boot_extra() {
    let path = plan_file("flagrustbad");

    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--rust",
        "turbo",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("Rust profile must be none, cli or all: turbo"),
        "stderr: {stderr}"
    );

    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--extras",
        "no-such-extra",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("boot extra not in the config tree: no-such-extra"),
        "stderr: {stderr}"
    );
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn flag_mode_debloat_adds_groups_and_items() {
    let path = plan_file("flagdebloat");
    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--debloat",
        "features, DiagTrack",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    // Three optional features, then DiagTrack.
    let text = std::fs::read_to_string(&path).expect("read the plan");
    assert!(text.contains("\"SMB1Protocol\""), "plan: {text}");
    assert!(text.contains("\"DiagTrack\""), "plan: {text}");
    check_plan(&path, &["debloat: 4"]);

    let _ = std::fs::remove_file(path);
}

#[test]
fn flag_mode_refuses_a_bad_debloat_item_with_code_3() {
    let path = plan_file("flagdebloatbad");
    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--debloat",
        "apps, no-such-debloat",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(3), "stderr: {stderr}");
    assert!(
        stderr.contains("debloat item not in the config tree: no-such-debloat"),
        "stderr: {stderr}"
    );
    assert!(!path.exists(), "no plan may be written on a refusal");
}

#[test]
fn flag_mode_usage_errors_exit_with_code_2() {
    // Missing --image.
    let output = run(&["wizard", "--preset", "safe", "--out", "x.json"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "stderr: {stderr}");
    assert!(
        stderr.contains("--image <path> is required when flags are used"),
        "stderr: {stderr}"
    );

    // Unknown flag.
    let output = run(&["wizard", "--bogus", "x"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "stderr: {stderr}");
    assert!(stderr.contains("unknown flag: --bogus"), "stderr: {stderr}");

    // Flag with no value.
    let output = run(&["wizard", "--preset"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "stderr: {stderr}");
    assert!(stderr.contains("--preset needs a value"), "stderr: {stderr}");

    // Two positional paths.
    let output = run(&["wizard", "one.json", "two.json"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "stderr: {stderr}");
    assert!(
        stderr.contains("unexpected argument: two.json"),
        "stderr: {stderr}"
    );
}

#[test]
fn custom_preset_supports_full_granular_flags() {
    let path = plan_file("customflags");
    let output = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--preset",
        "custom",
        "--profile",
        "extreme",
        "--tier",
        "T3",
        "--deep",
        "appx.xbox,payload.help",
        "--tweaks",
        "AllowTelemetry",
        "--tools",
        "ripgrep,bat",
        "--reset-base",
        "--out",
        path.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}\nstderr: {stderr}");
    check_plan(
        &path,
        &[
            "preset: custom",
            "profile: extreme",
            "deep tier: T3 with 2 items",
            "reset base: yes",
            "tweaks: 1",
            "rust: enabled, 2 tools",
        ],
    );

    let _ = std::fs::remove_file(path);
}

#[test]
fn target_os_flag_filters_win10_and_win11() {
    let win10_path = plan_file("target-os-win10");
    let out10 = run(&[
        "wizard",
        "--image",
        "G:/iso/win10.iso",
        "--os",
        "win10",
        "--preset",
        "safe",
        "--out",
        win10_path.to_str().unwrap(),
    ]);
    assert_eq!(
        out10.status.code(),
        Some(0),
        "win10 stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out10.stdout),
        String::from_utf8_lossy(&out10.stderr)
    );
    check_plan(&win10_path, &["target os: win10", "preset: safe"]);
    let json10 = std::fs::read_to_string(&win10_path).unwrap();
    assert!(!json10.contains("\"appx.copilot\""), "win10 plan should omit Win11-only appx.copilot");
    assert!(json10.contains("EnableFeeds"), "win10 plan should include EnableFeeds");
    assert!(!json10.contains("TurnOffWindowsCopilot"), "win10 plan should omit Win11 Copilot tweak");
    let _ = std::fs::remove_file(win10_path);

    let win11_path = plan_file("target-os-win11");
    let out11 = run(&[
        "wizard",
        "--image",
        "G:/iso/win11.iso",
        "--os",
        "win11",
        "--preset",
        "safe",
        "--out",
        win11_path.to_str().unwrap(),
    ]);
    assert_eq!(
        out11.status.code(),
        Some(0),
        "win11 stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out11.stdout),
        String::from_utf8_lossy(&out11.stderr)
    );
    check_plan(&win11_path, &["target os: win11", "preset: safe"]);
    let json11 = std::fs::read_to_string(&win11_path).unwrap();
    assert!(json11.contains("\"appx.copilot\""), "win11 plan should include appx.copilot");
    assert!(json11.contains("TurnOffWindowsCopilot"), "win11 plan should include TurnOffWindowsCopilot");
    assert!(!json11.contains("EnableFeeds"), "win11 plan should omit Win10 EnableFeeds tweak");
    let _ = std::fs::remove_file(win11_path);
}
