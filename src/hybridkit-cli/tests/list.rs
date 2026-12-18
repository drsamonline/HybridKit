//! Checks for the `list` command, against the real config tree.

use std::process::Output;

fn run(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_hybridkit-cli"))
        .args(args)
        .output()
        .expect("failed to run hybridkit-cli")
}

#[test]
fn list_prints_every_section() {
    let output = run(&["list"]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "list failed: {text}");
    assert!(text.contains("presets ("), "missing presets: {text}");
    assert!(text.contains("safe"), "missing the safe preset: {text}");
    assert!(text.contains("rust tools ("), "missing tools: {text}");
    assert!(text.contains("keep tags ("), "missing tags: {text}");
    assert!(text.contains("protected services ("), "missing services: {text}");
    assert!(text.contains("boot extras ("), "missing boot extras: {text}");
    assert!(text.contains("checklist items ("), "missing checklist: {text}");
    assert!(text.contains("registry: tweaks.json"), "missing registry: {text}");
    assert!(text.contains("debloat: "), "missing debloat: {text}");
    assert!(text.contains("replacements ("), "missing replacements: {text}");
    assert!(text.contains("support matrix ("), "missing matrix: {text}");
    assert!(
        text.lines().all(|line| line.chars().count() <= 100),
        "list lines should stay short: {text}"
    );
}

#[test]
fn list_debloat_shows_groups_and_item_ids() {
    let output = run(&["list", "debloat"]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "list debloat failed: {text}");
    assert!(text.contains("debloat groups (4)"), "missing groups: {text}");
    for group in ["  apps (", "  features (", "  tasks (", "  services ("] {
        assert!(text.contains(group), "missing {group}: {text}");
    }
    for item in ["Microsoft.BingWeather", "SMB1Protocol", "DiagTrack"] {
        assert!(text.contains(item), "missing {item}: {text}");
    }
    assert!(
        text.lines().all(|line| line.chars().count() <= 100),
        "list lines should stay short: {text}"
    );
}

#[test]
fn list_tools_names_winrust() {
    let output = run(&["list", "tools"]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "list tools failed: {text}");
    assert!(text.contains("winrust"), "missing WinRust: {text}");
}

#[test]
fn a_section_shows_only_itself() {
    let output = run(&["list", "matrix"]);
    let text = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "list matrix failed: {text}");
    assert!(text.contains("support matrix ("), "missing matrix: {text}");
    assert!(!text.contains("presets ("), "matrix must not print presets: {text}");
}

#[test]
fn list_refuses_an_unknown_section() {
    let output = run(&["list", "nonsense"]);

    assert!(!output.status.success(), "an unknown section must fail");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn list_presets_includes_new_safety_tiered_profiles() {
    let output = run(&["list", "presets"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "list presets failed: {text}");
    for id in [
        "lean",
        "extreme",
        "barebone",
        "working",
        "office",
        "laptop",
        "desktop",
        "gamer",
        "tiny",
        "vm",
        "privacy",
        "server-lite",
        "kiosk",
    ] {
        assert!(text.contains(id), "missing preset {id}: {text}");
    }
}
