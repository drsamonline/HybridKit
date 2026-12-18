//! Wizard: turn answers and a preset (or full custom overrides) into a plan.

use crate::config::ConfigSet;
use crate::plan::{
    tweak_id, BootMediaPlan, DeepItem, DeepPlan, DeepTier, ImagePlan, MultibootPlan, Plan,
    RustPlan,
};

/// Target kinds the wizard accepts.
pub const TARGET_KINDS: [&str; 3] = ["iso", "wim", "esd"];
/// Target Windows OS families the wizard accepts.
pub const TARGET_OS_LIST: [&str; 3] = ["auto", "win10", "win11"];
/// Rust profiles the wizard accepts.
pub const RUST_PROFILES: [&str; 3] = ["none", "cli", "all"];
/// Debloat groups the wizard accepts, and the config list each one names.
/// `keepApps` is a keep list, so it is not a removal group.
pub const DEBLOAT_GROUPS: [(&str, &str); 4] = [
    ("apps", "provisionedApps"),
    ("features", "optionalFeatures"),
    ("tasks", "scheduledTasks"),
    ("services", "services"),
];

/// Split a comma list into lower-case ids.
pub fn parse_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(|part| part.trim().to_lowercase())
        .filter(|part| !part.is_empty())
        .collect()
}

/// Split a comma list and keep the case. Debloat item ids and some tool ids have capitals.
pub fn parse_names(text: &str) -> Vec<String> {
    text.split(',')
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

/// Parse an image index answer. An empty answer uses 1, and ISO has no index.
pub fn index_for(kind: &str, raw: &str) -> Result<Option<u32>, String> {
    if kind == "iso" {
        return Ok(None);
    }
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(Some(1));
    }
    match raw.parse::<u32>() {
        Ok(value) if value >= 1 => Ok(Some(value)),
        _ => Err(format!("image index must be 1 or more: {raw}")),
    }
}

/// The preset to use when the user does not pick one: `safe` when the config
/// has it, else the first preset.
pub fn default_preset(config: &ConfigSet) -> String {
    if config.presets.iter().any(|preset| preset.id == "safe") {
        "safe".to_string()
    } else {
        config
            .presets
            .first()
            .map(|preset| preset.id.clone())
            .unwrap_or_default()
    }
}

/// One set of wizard answers, including optional granular `custom` overrides.
#[derive(Debug, Clone, Default)]
pub struct WizardChoices {
    pub kind: String,
    pub path: String,
    pub index: Option<u32>,
    pub preset: String,
    /// Extra keep tags on top of the preset's list.
    pub keep: Vec<String>,
    /// Rust profile, or `None` to keep the preset's.
    pub rust: Option<String>,
    pub boot_extras: Vec<String>,
    /// Debloat group names or item ids.
    pub debloat: Vec<String>,
    /// Optional profile override (`lean` or `extreme`).
    pub profile: Option<String>,
    /// Ask for `-ResetBase` component cleanup (refused after T3).
    pub reset_base: bool,
    /// Optional deep-tier override (`T0`..`T5`; `T5` is refused by `plan::validate`).
    pub tier: Option<DeepTier>,
    /// Optional explicit checklist item ids (replaces tier auto-selection when `Some`).
    pub deep_items: Option<Vec<String>>,
    /// Optional explicit registry tweak ids/names (replaces profile auto-selection when `Some`).
    pub tweaks: Option<Vec<String>>,
    /// Optional explicit Rust tool ids (replaces `rust` profile auto-selection when `Some`).
    pub rust_tools: Option<Vec<String>>,
    /// Optional multiboot configuration.
    pub multiboot: Option<MultibootPlan>,
    /// Optional target OS (`auto`, `win10`, `win11`).
    pub target_os: Option<String>,
}

/// Resolved defaults for a preset + optional profile/tier/keep overrides,
/// shared between the interactive CLI and GUI customizer.
#[derive(Debug, Clone)]
pub struct PresetDefaults {
    pub profile: String,
    pub tier: DeepTier,
    pub keep_tags: Vec<String>,
    pub deep_items: Vec<String>,
    pub debloat_items: Vec<String>,
    pub tweaks: Vec<String>,
    pub rust_tools: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum WizardError {
    #[error("target kind must be iso, wim or esd: {0}")]
    BadTargetKind(String),
    #[error("preset not in the config tree: {0}")]
    UnknownPreset(String),
    #[error("Rust profile must be none, cli or all: {0}")]
    BadRustProfile(String),
    #[error("target OS must be auto, win10 or win11: {0}")]
    BadTargetOs(String),
}

/// Resolve the default components, tweaks, debloat items and Rust tools for a
/// preset and optional overrides, filtered for `target_os`.
pub fn resolve_defaults(
    preset_id: &str,
    profile_override: Option<&str>,
    tier_override: Option<DeepTier>,
    extra_keep: &[String],
    target_os: &str,
    config: &ConfigSet,
) -> Result<PresetDefaults, WizardError> {
    if !TARGET_OS_LIST.contains(&target_os) {
        return Err(WizardError::BadTargetOs(target_os.to_string()));
    }
    let Some(preset) = config.find_preset(preset_id) else {
        return Err(WizardError::UnknownPreset(preset_id.to_string()));
    };

    let profile = profile_override
        .map(str::to_string)
        .unwrap_or_else(|| preset.profile.clone());
    let tier = tier_override.unwrap_or_else(|| {
        DeepTier::parse(&preset.deep_tier)
            .unwrap_or(DeepTier::T0)
            .min(DeepTier::T4)
    });

    let mut keep_tags = preset.keep.clone();
    for tag in extra_keep {
        if !keep_tags.contains(tag) {
            keep_tags.push(tag.clone());
        }
    }

    let protected: Vec<&str> = config
        .keep_tags
        .iter()
        .filter(|tag| keep_tags.contains(&tag.id))
        .flat_map(|tag| tag.protects.iter().map(String::as_str))
        .collect();

    let deep_items = config
        .checklist_items
        .iter()
        .filter_map(|item| DeepTier::parse(&item.tier).map(|t| (item, t)))
        .filter(|(item, t)| {
            *t <= tier
                && !item.blocked
                && item.supports_os(target_os)
                && !protected.contains(&item.id.as_str())
                && !preset.exclude.contains(&item.id)
        })
        .map(|(item, _)| item.id.clone())
        .collect();

    let debloat_items = config.expand_debloat(preset.default_debloat.iter().map(String::as_str));
    let tweaks = tweaks_for_profile(&profile, target_os, config);

    let rust_profile = if preset.rust_profile.is_empty() {
        "none"
    } else {
        preset.rust_profile.as_str()
    };
    let rust_tools = tools_for_rust_profile(rust_profile, config)?;

    Ok(PresetDefaults {
        profile,
        tier,
        keep_tags,
        deep_items,
        debloat_items,
        tweaks,
        rust_tools,
    })
}

fn tweaks_for_profile(profile: &str, target_os: &str, config: &ConfigSet) -> Vec<String> {
    let mut tweaks = Vec::new();
    for (hive, _, changes) in config.hive_iter(profile == "extreme") {
        for change in changes {
            if !change.supports_os(target_os) {
                continue;
            }
            let id = tweak_id(hive, &change.key, &change.name);
            if !tweaks.contains(&id) {
                tweaks.push(id);
            }
        }
    }
    tweaks
}

/// Expand a Rust profile (`"none"`, `"cli"`, or `"all"`) into matching tool ids.
pub fn tools_for_rust_profile(rust_profile: &str, config: &ConfigSet) -> Result<Vec<String>, WizardError> {
    if !RUST_PROFILES.contains(&rust_profile) {
        return Err(WizardError::BadRustProfile(rust_profile.to_string()));
    }
    Ok(match rust_profile {
        "cli" => config
            .rust_tools
            .iter()
            .filter(|tool| tool.category == "cli")
            .map(|tool| tool.id.clone())
            .collect(),
        "all" => config
            .rust_tools
            .iter()
            .map(|tool| tool.id.clone())
            .collect(),
        _ => Vec::new(),
    })
}

/// Make a plan from the answers and the loaded config tree.
///
/// The preset fills the profile, deep tier, keep tags and Rust profile; any
/// explicit overrides (`profile`, `tier`, `deep_items`, `tweaks`, `rust_tools`,
/// `debloat`, `multiboot`) customize those selections. The caller runs
/// `plan::validate` and `plan::validate_ids` before writing.
pub fn build_plan(choices: &WizardChoices, config: &ConfigSet) -> Result<Plan, WizardError> {
    if !TARGET_KINDS.contains(&choices.kind.as_str()) {
        return Err(WizardError::BadTargetKind(choices.kind.clone()));
    }

    let target_os = choices.target_os.as_deref().unwrap_or("auto").to_string();
    let defaults = resolve_defaults(
        &choices.preset,
        choices.profile.as_deref(),
        choices.tier,
        &choices.keep,
        &target_os,
        config,
    )?;
    let preset_def = config
        .find_preset(&choices.preset)
        .expect("resolve_defaults already checked preset");

    let items: Vec<DeepItem> = match &choices.deep_items {
        Some(explicit) => {
            let mut out = Vec::new();
            for id in explicit {
                if out.iter().any(|existing: &DeepItem| &existing.id == id) {
                    continue;
                }
                let tier = config
                    .checklist_items
                    .iter()
                    .find(|item| &item.id == id)
                    .and_then(|item| DeepTier::parse(&item.tier))
                    .unwrap_or(DeepTier::T0);
                out.push(DeepItem {
                    id: id.clone(),
                    tier,
                });
            }
            out
        }
        None => defaults
            .deep_items
            .into_iter()
            .map(|id| {
                let tier = config
                    .checklist_items
                    .iter()
                    .find(|item| item.id == id)
                    .and_then(|item| DeepTier::parse(&item.tier))
                    .unwrap_or(DeepTier::T0);
                DeepItem { id, tier }
            })
            .collect(),
    };

    let (rust_enabled, tools) = match &choices.rust_tools {
        Some(explicit) => {
            let mut unique = Vec::new();
            for id in explicit {
                if !unique.contains(id) {
                    unique.push(id.clone());
                }
            }
            (!unique.is_empty(), unique)
        }
        None => match &choices.rust {
            Some(rust) => {
                let list = tools_for_rust_profile(rust, config)?;
                (rust != "none", list)
            }
            None => (
                !preset_def.rust_profile.is_empty() && preset_def.rust_profile != "none",
                defaults.rust_tools,
            ),
        },
    };

    let mut debloat = defaults.debloat_items;
    for item in config.expand_debloat(choices.debloat.iter().map(String::as_str)) {
        if !debloat.contains(&item) {
            debloat.push(item);
        }
    }

    let tweaks = match &choices.tweaks {
        Some(explicit) => {
            let mut unique = Vec::new();
            for entry in explicit {
                if !unique.contains(entry) {
                    unique.push(entry.clone());
                }
            }
            unique
        }
        None => defaults.tweaks,
    };

    // If the user overrode the base profile on a fixed preset, record `custom`
    // as the plan's preset when `custom` exists in the config tree.
    let plan_preset = if choices
        .profile
        .as_deref()
        .is_some_and(|p| p != preset_def.profile)
        && config.find_preset("custom").is_some()
    {
        "custom".to_string()
    } else {
        preset_def.id.clone()
    };

    Ok(Plan {
        version: config.schema_version.clone(),
        preset: Some(plan_preset),
        profile: defaults.profile,
        image: ImagePlan {
            path: choices.path.clone(),
            index: choices.index,
            kind: choices.kind.clone(),
            target_os,
        },
        tweaks,
        debloat,
        deep: DeepPlan {
            tier: defaults.tier,
            items,
        },
        rust: RustPlan {
            enabled: rust_enabled,
            tools,
        },
        boot_media: if choices.boot_extras.is_empty() {
            None
        } else {
            Some(BootMediaPlan {
                extras: choices.boot_extras.clone(),
            })
        },
        multiboot: choices.multiboot.clone(),
        keep_tags: Some(defaults.keep_tags),
        reset_base: choices.reset_base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConfigRoot;

    fn config() -> ConfigSet {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        ConfigRoot::new(path).load().expect("the repo tree must load")
    }

    fn choices(preset: &str) -> WizardChoices {
        WizardChoices {
            kind: "iso".to_string(),
            path: "G:/iso/win10.iso".to_string(),
            preset: preset.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn the_safe_preset_fills_a_valid_plan() {
        let config = config();
        let plan = build_plan(&choices("safe"), &config).expect("safe preset must build");

        assert_eq!(plan.preset.as_deref(), Some("safe"));
        assert_eq!(plan.profile, "lean");
        assert_eq!(plan.deep.tier, DeepTier::T0);
        assert!(plan.rust.enabled);
        assert!(!plan.tweaks.is_empty());
        assert!(crate::plan::validate(&plan).is_ok());
        assert!(crate::plan::validate_ids(&plan, &config).is_ok());
    }

    #[test]
    fn a_kept_tag_drops_the_item_it_protects() {
        let config = config();
        let plan = build_plan(&choices("unsafe-lab"), &config).expect("preset must build");
        assert!(
            plan.deep.items.iter().any(|item| item.id == "appx.store"),
            "T4 without the store tag must list appx.store"
        );

        let mut with_store = choices("unsafe-lab");
        with_store.keep.push("store".to_string());
        let plan = build_plan(&with_store, &config).expect("preset must build");
        assert!(
            !plan.deep.items.iter().any(|item| item.id == "appx.store"),
            "the store tag must drop appx.store"
        );
        assert!(plan.keep_tags.expect("tags").contains(&"store".to_string()));
    }

    #[test]
    fn blocked_items_never_enter_the_plan() {
        let config = config();
        let plan = build_plan(&choices("unsafe-lab"), &config).expect("preset must build");

        assert!(!plan.deep.items.iter().any(|item| item.id == "appx.webview2"));
        assert!(!plan.deep.items.iter().any(|item| item.id == "core.wow64"));
    }

    #[test]
    fn the_rust_override_changes_the_tools() {
        let config = config();
        let mut answers = choices("developer");
        answers.rust = Some("none".to_string());
        let plan = build_plan(&answers, &config).expect("preset must build");
        assert!(!plan.rust.enabled);
        assert!(plan.rust.tools.is_empty());

        let mut answers = choices("safe");
        answers.rust = Some("all".to_string());
        let plan = build_plan(&answers, &config).expect("preset must build");
        assert!(plan.rust.tools.len() > 30);
    }

    #[test]
    fn unknown_answers_are_refused() {
        let config = config();

        let mut answers = choices("safe");
        answers.preset = "nope".to_string();
        assert!(matches!(
            build_plan(&answers, &config),
            Err(WizardError::UnknownPreset(_))
        ));

        let mut answers = choices("safe");
        answers.kind = "live".to_string();
        assert!(matches!(
            build_plan(&answers, &config),
            Err(WizardError::BadTargetKind(_))
        ));

        let mut answers = choices("safe");
        answers.rust = Some("turbo".to_string());
        assert!(matches!(
            build_plan(&answers, &config),
            Err(WizardError::BadRustProfile(_))
        ));
    }

    #[test]
    fn plan_validation_catches_bad_keep_tags_and_boot_extras() {
        let config = config();

        let mut answers = choices("safe");
        answers.keep.push("nope".to_string());
        let plan = build_plan(&answers, &config).expect("the wizard copies the tag");
        assert!(matches!(
            crate::plan::validate_ids(&plan, &config),
            Err(crate::plan::PlanError::UnknownKeepTag(_))
        ));

        let mut answers = choices("safe");
        answers.boot_extras.push("nope".to_string());
        let plan = build_plan(&answers, &config).expect("the wizard copies the extra");
        assert!(matches!(
            crate::plan::validate_ids(&plan, &config),
            Err(crate::plan::PlanError::UnknownBootExtra(_))
        ));
    }

    #[test]
    fn debloat_groups_and_items_fill_the_plan() {
        let config = config();
        let mut answers = choices("safe");
        answers.debloat = vec![
            "services".to_string(),
            "Microsoft.BingWeather".to_string(),
            "services".to_string(),
        ];
        let plan = build_plan(&answers, &config).expect("preset must build");

        assert!(plan.debloat.contains(&"DiagTrack".to_string()));
        assert!(plan.debloat.contains(&"Microsoft.BingWeather".to_string()));
        assert_eq!(
            plan.debloat.iter().filter(|item| *item == "DiagTrack").count(),
            1,
            "a repeated group adds each item once"
        );
        assert!(crate::plan::validate_ids(&plan, &config).is_ok());
    }

    #[test]
    fn an_unknown_debloat_item_is_left_for_plan_validation() {
        let config = config();
        let mut answers = choices("safe");
        answers.debloat = vec!["no-such-item".to_string()];
        let plan = build_plan(&answers, &config).expect("the wizard copies the item");
        assert!(matches!(
            crate::plan::validate_ids(&plan, &config),
            Err(crate::plan::PlanError::UnknownDebloat(_))
        ));
    }

    #[test]
    fn list_parsers_keep_or_drop_case() {
        assert_eq!(parse_list(" Store, fonts ,, "), vec!["store", "fonts"]);
        assert_eq!(
            parse_names(" Microsoft.BingWeather , services "),
            vec!["Microsoft.BingWeather", "services"]
        );
    }

    #[test]
    fn the_image_index_defaults_to_one_for_wim() {
        assert_eq!(index_for("iso", "5"), Ok(None));
        assert_eq!(index_for("wim", ""), Ok(Some(1)));
        assert_eq!(index_for("esd", " 3 "), Ok(Some(3)));
        assert!(index_for("wim", "0").is_err());
    }

    #[test]
    fn the_default_preset_is_safe() {
        let config = config();
        assert_eq!(default_preset(&config), "safe");
    }

    #[test]
    fn extreme_tweaks_have_no_duplicates() {
        let config = config();
        let plan = build_plan(&choices("performance"), &config).expect("preset must build");
        let mut names = plan.tweaks.clone();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), plan.tweaks.len());
    }

    #[test]
    fn custom_profile_allows_full_manual_overrides() {
        let config = config();
        let mut answers = choices("custom");
        answers.profile = Some("extreme".to_string());
        answers.tier = Some(DeepTier::T3);
        answers.deep_items = Some(vec!["appx.xbox".to_string(), "payload.help".to_string()]);
        answers.tweaks = Some(vec!["AllowTelemetry".to_string()]);
        answers.rust_tools = Some(vec!["ripgrep".to_string(), "bat".to_string()]);
        answers.reset_base = true;

        let plan = build_plan(&answers, &config).expect("custom builds");
        assert_eq!(plan.preset.as_deref(), Some("custom"));
        assert_eq!(plan.profile, "extreme");
        assert_eq!(plan.deep.tier, DeepTier::T3);
        assert_eq!(plan.deep.items.len(), 2);
        assert_eq!(plan.tweaks, vec!["AllowTelemetry".to_string()]);
        assert_eq!(plan.rust.tools, vec!["ripgrep".to_string(), "bat".to_string()]);
        assert!(crate::plan::validate(&plan).is_ok());
        assert!(crate::plan::validate_ids(&plan, &config).is_ok());
    }

    #[test]
    fn all_requested_profiles_and_presets_build_valid_plans() {
        let config = config();
        for preset_id in [
            "safe",
            "lean",
            "working",
            "office",
            "laptop",
            "desktop",
            "privacy",
            "developer",
            "performance",
            "gaming",
            "gamer",
            "extreme",
            "vm",
            "server-lite",
            "minimal",
            "tiny",
            "barebone",
            "kiosk",
            "custom",
            "unsafe-lab",
        ] {
            let plan = build_plan(&choices(preset_id), &config)
                .unwrap_or_else(|e| panic!("preset {preset_id} failed: {e}"));
            crate::plan::validate(&plan)
                .unwrap_or_else(|e| panic!("preset {preset_id} failed validate: {e}"));
            crate::plan::validate_ids(&plan, &config)
                .unwrap_or_else(|e| panic!("preset {preset_id} failed validate_ids: {e}"));
        }
    }

    #[test]
    fn laptop_keeps_hibernation_while_vm_drops_it() {
        let config = config();
        let laptop = build_plan(&choices("laptop"), &config).expect("laptop builds");
        let vm = build_plan(&choices("vm"), &config).expect("vm builds");
        assert!(laptop.keep_tags.as_ref().unwrap().iter().any(|t| t == "hibernation"));
        assert!(!vm.keep_tags.as_ref().unwrap().iter().any(|t| t == "hibernation"));
    }

    #[test]
    fn target_os_filters_win10_and_win11_items_and_tweaks() {
        let config = config();

        let mut win10 = choices("performance");
        win10.target_os = Some("win10".to_string());
        let p10 = build_plan(&win10, &config).expect("win10 builds");
        assert!(p10.deep.items.iter().any(|i| i.id == "appx.mixedreality"));
        assert!(!p10.deep.items.iter().any(|i| i.id == "cap.notepad"));
        assert!(!p10.deep.items.iter().any(|i| i.id == "appx.copilot"));
        assert!(p10.tweaks.iter().any(|t| t.contains("EnableFeeds")));
        assert!(!p10.tweaks.iter().any(|t| t.contains("TurnOffWindowsCopilot")));

        let mut win11 = choices("performance");
        win11.target_os = Some("win11".to_string());
        let p11 = build_plan(&win11, &config).expect("win11 builds");
        assert!(!p11.deep.items.iter().any(|i| i.id == "appx.mixedreality"));
        assert!(p11.deep.items.iter().any(|i| i.id == "cap.notepad"));
        assert!(p11.deep.items.iter().any(|i| i.id == "appx.copilot"));
        assert!(!p11.tweaks.iter().any(|t| t.contains("EnableFeeds")));
        assert!(p11.tweaks.iter().any(|t| t.contains("TurnOffWindowsCopilot")));
    }
}
