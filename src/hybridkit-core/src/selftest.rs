//! Internal checks: `hybridkit-cli test` and the GUI run these and report
//! pass or fail. They read the loaded config tree and change nothing.

use crate::config::ConfigSet;
use crate::deep;
use crate::plan::DeepTier;
use crate::rust_tools::WinRustTool;

/// One internal check.
#[derive(Debug, Clone)]
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

impl Check {
    /// Report line: `ok   name: detail` or `FAIL name: detail`.
    pub fn line(&self) -> String {
        let state = if self.ok { "ok  " } else { "FAIL" };
        format!("{state} {}: {}", self.name, self.detail)
    }
}

fn check(name: &'static str, problems: Vec<String>, ok_detail: String) -> Check {
    if problems.is_empty() {
        Check {
            name,
            ok: true,
            detail: ok_detail,
        }
    } else {
        Check {
            name,
            ok: false,
            detail: problems.join("; "),
        }
    }
}

/// Run every internal check against the loaded config tree.
pub fn run(config: &ConfigSet) -> Vec<Check> {
    let mut checks = Vec::new();

    // Presets name a known profile and an allowed tier.
    let bad_presets: Vec<String> = config
        .presets
        .iter()
        .filter(|preset| {
            let profile_ok = matches!(preset.profile.as_str(), "lean" | "extreme");
            let tier_ok = DeepTier::parse(&preset.deep_tier)
                .map(deep::tier_allowed)
                .unwrap_or(false);
            !profile_ok || !tier_ok
        })
        .map(|preset| preset.id.clone())
        .collect();
    checks.push(check(
        "presets",
        bad_presets,
        format!(
            "{} presets use known profiles and allowed tiers",
            config.presets.len()
        ),
    ));

    // Every keep tag protects checklist items that exist.
    let item_ids: Vec<&str> = config
        .checklist_items
        .iter()
        .map(|item| item.id.as_str())
        .collect();
    let mut bad_tags = Vec::new();
    for tag in &config.keep_tags {
        for id in &tag.protects {
            if !item_ids.contains(&id.as_str()) {
                bad_tags.push(format!("{} protects unknown item {}", tag.id, id));
            }
        }
    }
    checks.push(check(
        "keep tags",
        bad_tags,
        format!(
            "{} keep tags protect checklist items that exist",
            config.keep_tags.len()
        ),
    ));

    // Rust tool ids are unique, and each tool has usable installer data.
    let mut seen_tools: Vec<&str> = Vec::new();
    let mut bad_tools = Vec::new();
    for tool in &config.rust_tools {
        if seen_tools.contains(&tool.id.as_str()) {
            bad_tools.push(format!("repeated Rust tool id {}", tool.id));
        }
        seen_tools.push(tool.id.as_str());

        let package = match tool.install.as_str() {
            "winget" => tool.winget.is_empty(),
            "cargo" => tool.crate_name.is_empty(),
            "github" => tool.repo.is_empty() || tool.asset.is_empty(),
            _ => true,
        };
        if package {
            bad_tools.push(format!(
                "{} has no usable installer data ({})",
                tool.id, tool.install
            ));
        }
    }
    checks.push(check(
        "rust tools",
        bad_tools,
        format!(
            "{} Rust tool ids are unique and have installer data",
            config.rust_tools.len()
        ),
    ));

    // Debloat lists hold no repeated item.
    let mut dup_debloat = Vec::new();
    for (name, list) in config.debloat.lists() {
        let mut seen: Vec<&str> = Vec::new();
        for item in list {
            if seen.contains(&item.as_str()) {
                dup_debloat.push(format!("{name} repeats {item}"));
            }
            seen.push(item.as_str());
        }
    }
    checks.push(check(
        "debloat",
        dup_debloat,
        "the debloat lists have no repeated items".to_string(),
    ));

    // Every registry change uses a supported value type.
    let mut bad_tweaks = Vec::new();
    let all_tweaks = config.tweaks.all().chain(config.extreme.all());
    let mut tweak_count = 0;
    for change in all_tweaks {
        tweak_count += 1;
        if !matches!(change.value_type.as_str(), "REG_DWORD" | "REG_QWORD" | "REG_SZ" | "REG_EXPAND_SZ") {
            bad_tweaks.push(format!(
                "{} has unsupported type {}",
                change.name, change.value_type
            ));
        }
    }
    checks.push(check(
        "tweaks",
        bad_tweaks,
        format!("{tweak_count} registry changes use supported types"),
    ));

    // The refusal rules still refuse what they must.
    let mut bad_rules = Vec::new();
    if deep::tier_allowed(DeepTier::T5) {
        bad_rules.push("T5 is allowed".to_string());
    }
    if deep::reset_base_allowed(DeepTier::T4) {
        bad_rules.push("-ResetBase after T4 is allowed".to_string());
    }
    if !deep::reset_base_allowed(DeepTier::T3) {
        bad_rules.push("-ResetBase after T3 is refused".to_string());
    }
    checks.push(check(
        "refusal rules",
        bad_rules,
        "T5 is refused and -ResetBase is refused after T3".to_string(),
    ));

    // Protected services are never disabled in tweaks, extreme, or debloat.
    let mut bad_services = Vec::new();
    let is_protected = |name: &str| {
        config
            .protected_services
            .iter()
            .any(|item| item.eq_ignore_ascii_case(name))
    };
    for (file, sets) in [("tweaks.json", &config.tweaks), ("extreme.json", &config.extreme)] {
        for change in &sets.system {
            if let Some(svc) = crate::config::disabled_service_name(change) {
                if is_protected(svc) {
                    bad_services.push(format!("{file} disables protected service {svc}"));
                }
            }
        }
    }
    for svc in &config.debloat.services {
        if is_protected(svc) {
            bad_services.push(format!("debloat.json removes protected service {svc}"));
        }
    }
    checks.push(check(
        "protected services",
        bad_services,
        format!(
            "{} protected services are never disabled or removed",
            config.protected_services.len()
        ),
    ));

    // No invented WinRust hash is held in code.
    let mut invented = Vec::new();
    for tool in WinRustTool::default_expectations() {
        if tool.expected_sha256.is_some() {
            invented.push(format!("{} has a hard-coded hash", tool.name));
        }
    }
    checks.push(check(
        "WinRust hash",
        invented,
        "no WinRust hash is hard-coded; the value must come from data".to_string(),
    ));

    checks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConfigRoot;
    use std::path::Path;

    fn config() -> ConfigSet {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        ConfigRoot::new(path).load().expect("the repo tree must load")
    }

    #[test]
    fn every_check_passes_on_the_repo_tree() {
        let checks = run(&config());

        assert!(checks.len() >= 5);
        for check in &checks {
            assert!(check.ok, "{}", check.line());
            assert!(check.line().starts_with("ok  "), "{}", check.line());
        }
    }

    #[test]
    fn a_repeated_tool_id_fails_the_rust_tools_check() {
        let mut config = config();
        let first = config.rust_tools[0].clone();
        config.rust_tools.push(first);

        let checks = run(&config);
        let check = checks
            .iter()
            .find(|check| check.name == "rust tools")
            .expect("rust tools check");
        assert!(!check.ok, "{}", check.line());
        assert!(check.line().starts_with("FAIL"), "{}", check.line());
    }

    #[test]
    fn a_tool_without_installer_data_fails_the_rust_tools_check() {
        let mut config = config();
        config.rust_tools[0].winget.clear();

        let checks = run(&config);
        let check = checks
            .iter()
            .find(|check| check.name == "rust tools")
            .expect("rust tools check");
        assert!(!check.ok, "{}", check.line());
    }
}
