//! Checks for the `plan` command, against the real config tree.

use std::path::PathBuf;
use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

fn plan_file(name: &str, body: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("hybridkit-plan-{name}.json"));
    std::fs::write(&path, body).expect("write the test plan");
    path
}

/// A plan that uses only real ids from the config tree.
fn valid_plan() -> String {
    r#"{
  "version": "1",
  "preset": "safe",
  "profile": "lean",
  "image": { "path": "install.wim", "index": 1, "kind": "wim" },
  "tweaks": ["AllowTelemetry"],
  "debloat": ["Microsoft.BingWeather"],
  "deep": { "tier": "T2", "items": [{ "id": "feat.wsl", "tier": "T2" }] },
  "rust": { "enabled": true, "tools": ["ripgrep"] },
  "keep_tags": ["defender"],
  "boot_media": { "extras": ["win10pe"] },
  "multiboot": { "mode": "separate", "sources": ["win10_1903_22H2", "win11_24H2_26H2"] },
  "reset_base": false
}"#
    .to_string()
}

fn plan_with(from: &str, to: &str) -> String {
    let body = valid_plan();
    assert!(body.contains(from), "the test plan has no {from}");
    body.replace(from, to)
}

/// Run the command, then check its exit code and its error text.
fn refused(name: &str, body: &str, code: i32, message: &str) {
    let path = plan_file(name, body);
    let output = run(&["plan", path.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(code), "stderr: {stderr}");
    assert!(stderr.contains(message), "stderr: {stderr}");

    let _ = std::fs::remove_file(path);
}

/// Swap one id in the valid plan and expect a code 3 refusal.
fn refused_id(name: &str, from: &str, to: &str, message: &str) {
    refused(name, &plan_with(from, to), 3, message);
}

#[test]
fn a_valid_plan_passes() {
    let path = plan_file("valid", &valid_plan());
    let output = run(&["plan", path.to_str().unwrap()]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "output: {text}");
    assert!(text.contains("deep tier: T2"), "missing tier: {text}");
    assert!(text.contains("preset: safe"), "missing preset: {text}");
    assert!(
        text.contains("multiboot: separate mode, 2 sources"),
        "missing multiboot: {text}"
    );
    assert!(text.contains("config:"), "missing config: {text}");
    assert!(text.contains("validation: ok"), "missing result: {text}");

    let _ = std::fs::remove_file(path);
}

#[test]
fn a_t5_plan_is_refused_with_code_7() {
    refused("t5", &plan_with("\"T2\"", "\"T5\""), 7, "deep tier T5");
}

#[test]
fn a_t5_item_inside_the_plan_is_refused() {
    // T3 plan, one T5 item inside it.
    let body = plan_with("\"deep\": { \"tier\": \"T2\"", "\"deep\": { \"tier\": \"T3\"")
        .replace(
            "\"id\": \"feat.wsl\", \"tier\": \"T2\"",
            "\"id\": \"feat.wsl\", \"tier\": \"T5\"",
        );

    refused("t5item", &body, 7, "deep tier T5");
}

#[test]
fn reset_base_after_t3_is_refused() {
    // T4 plus reset_base is the refused pair.
    let body = valid_plan()
        .replace("\"T2\"", "\"T4\"")
        .replace("\"reset_base\": false", "\"reset_base\": true");

    refused("resetbase", &body, 7, "ResetBase");
}

#[test]
fn a_plan_without_an_image_kind_is_refused() {
    refused_id(
        "nokind",
        "\"kind\": \"wim\"",
        "\"kind\": \"\"",
        "image kind is missing",
    );
}

#[test]
fn an_unknown_preset_is_refused() {
    refused_id(
        "preset",
        "\"safe\"",
        "\"no-such-preset\"",
        "preset not in the config tree: no-such-preset",
    );
}

#[test]
fn a_preset_with_another_profile_is_refused() {
    refused_id(
        "mismatch",
        "\"lean\"",
        "\"extreme\"",
        "preset safe uses profile lean, but the plan uses extreme",
    );
}

#[test]
fn an_unknown_profile_is_refused() {
    // No preset, so only the profile check can fail.
    let body = valid_plan()
        .replace("  \"preset\": \"safe\",\n", "")
        .replace("\"lean\"", "\"turbo\"");

    refused("profile", &body, 3, "profile not in the config tree: turbo");
}

#[test]
fn an_unknown_tweak_is_refused() {
    refused_id(
        "tweak",
        "\"AllowTelemetry\"",
        "\"NotATweak\"",
        "tweak not in the config tree: NotATweak",
    );
}

#[test]
fn an_unknown_debloat_item_is_refused() {
    refused_id(
        "debloat",
        "\"Microsoft.BingWeather\"",
        "\"Not.An.App\"",
        "debloat item not in the config tree: Not.An.App",
    );
}

#[test]
fn an_unknown_rust_tool_is_refused() {
    refused_id(
        "tool",
        "\"ripgrep\"",
        "\"not-a-tool\"",
        "Rust tool not in the config tree: not-a-tool",
    );
}

#[test]
fn an_unknown_deep_item_is_refused() {
    refused_id(
        "deep",
        "\"feat.wsl\"",
        "\"feat.not-real\"",
        "deep item not in the config tree: feat.not-real",
    );
}

#[test]
fn an_unknown_keep_tag_is_refused() {
    refused_id(
        "tag",
        "\"defender\"",
        "\"no-such-tag\"",
        "keep tag not in the config tree: no-such-tag",
    );
}

#[test]
fn an_unknown_boot_extra_is_refused() {
    refused_id(
        "boot",
        "\"win10pe\"",
        "\"no-such-extra\"",
        "boot extra not in the config tree: no-such-extra",
    );
}

#[test]
fn combined_mode_is_accepted() {
    let path = plan_file(
        "combined",
        &plan_with("\"mode\": \"separate\"", "\"mode\": \"combined\""),
    );
    let output = run(&["plan", path.to_str().unwrap()]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert_eq!(output.status.code(), Some(0), "output: {text}");
    assert!(text.contains("validation: ok"), "output: {text}");

    let _ = std::fs::remove_file(path);
}

#[test]
fn an_old_plan_version_is_refused() {
    refused_id(
        "version",
        "\"version\": \"1\"",
        "\"version\": \"2\"",
        "plan version 2 does not match the config schema version 1",
    );
}

#[test]
fn an_unknown_multiboot_mode_is_refused() {
    refused_id(
        "mbmode",
        "\"mode\": \"separate\"",
        "\"mode\": \"merged\"",
        "multiboot mode not supported: merged; use separate or combined",
    );
}

#[test]
fn an_unknown_multiboot_source_is_refused() {
    refused_id(
        "mbsource",
        "\"win10_1903_22H2\"",
        "\"win7_legacy\"",
        "multiboot source not in the config tree: win7_legacy",
    );
}

#[test]
fn a_missing_file_exits_with_code_3() {
    let output = run(&["plan", "C:/this/plan/does/not/exist.json"]);

    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn broken_json_exits_with_code_3() {
    let path = plan_file("broken", "{ not json");
    let output = run(&["plan", path.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(3));

    let _ = std::fs::remove_file(path);
}

#[test]
fn no_plan_path_is_a_usage_error() {
    let output = run(&["plan"]);

    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn plan_json_outputs_valid_json_with_analysis() {
    let path = plan_file("json", &valid_plan());
    let output = run(&["plan", path.to_str().unwrap(), "--json"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "stdout: {stdout}");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(parsed["valid"], true);
    assert!(parsed["analysis"]["safety"].is_string());

    let _ = std::fs::remove_file(path);
}
