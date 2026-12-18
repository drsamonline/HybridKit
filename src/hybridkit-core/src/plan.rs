//! Plan model and validation.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::ConfigSet;
use crate::deep;

/// A plan is the contract between the user choice and the build step.
///
/// The Rust tool should keep the same plan shape as the PowerShell
/// prototype until there is a clear reason to change it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub version: String,
    #[serde(default)]
    pub preset: Option<String>,
    pub profile: String,
    pub image: ImagePlan,
    #[serde(default)]
    pub tweaks: Vec<String>,
    #[serde(default)]
    pub debloat: Vec<String>,
    pub deep: DeepPlan,
    pub rust: RustPlan,
    #[serde(default)]
    pub boot_media: Option<BootMediaPlan>,
    #[serde(default)]
    pub multiboot: Option<MultibootPlan>,
    #[serde(default)]
    pub keep_tags: Option<Vec<String>>,
    /// Ask for `-ResetBase` component cleanup. Refused after T3.
    #[serde(default)]
    pub reset_base: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImagePlan {
    pub path: String,
    pub index: Option<u32>,
    pub kind: String,
    #[serde(default = "default_target_os")]
    pub target_os: String,
}

fn default_target_os() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepPlan {
    pub tier: DeepTier,
    pub items: Vec<DeepItem>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Ord, PartialOrd)]
pub enum DeepTier {
    T0,
    T1,
    T2,
    T3,
    T4,
    T5,
}

impl DeepTier {
    pub fn parse(text: &str) -> Option<DeepTier> {
        match text {
            "T0" => Some(DeepTier::T0),
            "T1" => Some(DeepTier::T1),
            "T2" => Some(DeepTier::T2),
            "T3" => Some(DeepTier::T3),
            "T4" => Some(DeepTier::T4),
            "T5" => Some(DeepTier::T5),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DeepTier::T0 => "T0",
            DeepTier::T1 => "T1",
            DeepTier::T2 => "T2",
            DeepTier::T3 => "T3",
            DeepTier::T4 => "T4",
            DeepTier::T5 => "T5",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepItem {
    pub id: String,
    pub tier: DeepTier,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustPlan {
    pub enabled: bool,
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootMediaPlan {
    pub extras: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultibootPlan {
    pub mode: String,
    pub sources: Vec<String>,
}

/// Read a plan file. Does not validate it; call [`validate`] for that.
pub fn read_plan(path: impl AsRef<Path>) -> Result<Plan, PlanError> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path).map_err(|source| PlanError::Read {
        path: path.to_path_buf(),
        source,
    })?;

    serde_json::from_str(&text).map_err(|error| PlanError::Parse {
        reason: error.to_string(),
    })
}

/// Write a plan as pretty JSON with a trailing newline.
pub fn write_plan(plan: &Plan, path: impl AsRef<Path>) -> Result<(), PlanError> {
    let path = path.as_ref();
    let text = serde_json::to_string_pretty(plan).map_err(|error| PlanError::Encode {
        reason: error.to_string(),
    })?;

    std::fs::write(path, format!("{text}\n")).map_err(|source| PlanError::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Check the ids in a plan against the loaded config tree.
///
/// A plan may only name ids that the config tree holds, so a typo fails here
/// and not later, halfway through a build.
/// Return the first wanted id that the known ids do not hold.
fn first_unknown<'a>(
    known: impl IntoIterator<Item = &'a str>,
    wanted: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let known: Vec<&str> = known.into_iter().collect();
    wanted.into_iter().find(|id| !known.contains(id))
}

/// Format a canonical qualified tweak identifier (`<hive>:<key>\<name>`).
pub fn tweak_id(hive: &str, key: &str, name: &str) -> String {
    format!("{hive}:{key}\\{name}")
}

/// Check whether `plan.tweaks` selects a given registry change (by qualified id
/// or legacy bare value name).
pub fn tweak_selected(selected: &[String], hive: &str, key: &str, name: &str) -> bool {
    let qualified = tweak_id(hive, key, name);
    selected.iter().any(|entry| entry == &qualified || entry == name)
}

pub fn validate_ids(plan: &Plan, config: &ConfigSet) -> Result<(), PlanError> {
    if plan.version != config.schema_version {
        return Err(PlanError::PlanVersionMismatch {
            version: plan.version.clone(),
            schema_version: config.schema_version.clone(),
        });
    }

    if !matches!(plan.image.target_os.as_str(), "auto" | "win10" | "win11") {
        return Err(PlanError::UnknownTargetOs(plan.image.target_os.clone()));
    }

    if let Some(id) = &plan.preset {
        let Some(preset) = config.presets.iter().find(|known| &known.id == id) else {
            return Err(PlanError::UnknownPreset(id.clone()));
        };
        if id != "custom" && preset.profile != plan.profile {
            return Err(PlanError::PresetProfileMismatch {
                preset: id.clone(),
                preset_profile: preset.profile.clone(),
                profile: plan.profile.clone(),
            });
        }
    }

    if !config
        .presets
        .iter()
        .any(|preset| preset.profile == plan.profile)
    {
        return Err(PlanError::UnknownProfile(plan.profile.clone()));
    }

    let mut known_tweaks: Vec<String> = Vec::new();
    for (hive, _, sets) in config.hive_iter(true) {
        for change in sets {
            known_tweaks.push(change.name.clone());
            known_tweaks.push(tweak_id(hive, &change.key, &change.name));
        }
    }
    if let Some(unknown) = first_unknown(
        known_tweaks.iter().map(String::as_str),
        plan.tweaks.iter().map(String::as_str),
    ) {
        return Err(PlanError::UnknownTweak(unknown.to_string()));
    }

    let debloat_lists = config.debloat.lists();
    let debloat_items = debloat_lists
        .iter()
        .flat_map(|(_, list)| list.iter().map(String::as_str));
    if let Some(unknown) = first_unknown(debloat_items, plan.debloat.iter().map(String::as_str)) {
        return Err(PlanError::UnknownDebloat(unknown.to_string()));
    }

    let checklist_ids = config.checklist_items.iter().map(|item| item.id.as_str());
    let deep_ids = plan.deep.items.iter().map(|item| item.id.as_str());
    if let Some(unknown) = first_unknown(checklist_ids, deep_ids) {
        return Err(PlanError::UnknownDeepItem(unknown.to_string()));
    }

    if let Some(tags) = &plan.keep_tags {
        let known = config.keep_tags.iter().map(|tag| tag.id.as_str());
        if let Some(unknown) = first_unknown(known, tags.iter().map(String::as_str)) {
            return Err(PlanError::UnknownKeepTag(unknown.to_string()));
        }
    }

    if let Some(boot) = &plan.boot_media {
        let known = config.boot_extras.iter().map(|extra| extra.id.as_str());
        if let Some(unknown) = first_unknown(known, boot.extras.iter().map(String::as_str)) {
            return Err(PlanError::UnknownBootExtra(unknown.to_string()));
        }
    }

    let known = config.rust_tools.iter().map(|tool| tool.id.as_str());
    if let Some(unknown) = first_unknown(known, plan.rust.tools.iter().map(String::as_str)) {
        return Err(PlanError::UnknownRustTool(unknown.to_string()));
    }

    if let Some(multiboot) = &plan.multiboot {
        if crate::multiboot::MultibootMode::parse(&multiboot.mode).is_none() {
            return Err(PlanError::UnknownMultibootMode(multiboot.mode.clone()));
        }

        let known = config.versions.iter().map(|version| version.id.as_str());
        if let Some(unknown) = first_unknown(known, multiboot.sources.iter().map(String::as_str)) {
            return Err(PlanError::UnknownMultibootSource(unknown.to_string()));
        }
    }

    Ok(())
}

/// `1 item`, `2 items`: a count with the right word for it.
fn count_label(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The plan fields as text lines, without indentation. The CLI and the GUI
/// print the same lines.
pub fn summary_lines(plan: &Plan) -> Vec<String> {
    let mut lines = vec![format!("version: {}", plan.version)];
    lines.push(format!("profile: {}", plan.profile));
    match plan.image.index {
        Some(index) => lines.push(format!(
            "image: {} (index {index}, {})",
            plan.image.path, plan.image.kind
        )),
        None => lines.push(format!("image: {} ({})", plan.image.path, plan.image.kind)),
    }
    if plan.image.target_os != "auto" {
        lines.push(format!("target os: {}", plan.image.target_os));
    }
    lines.push(format!(
        "deep tier: {} with {}",
        plan.deep.tier.label(),
        count_label(plan.deep.items.len(), "item", "items")
    ));
    lines.push(format!(
        "reset base: {}",
        if plan.reset_base { "yes" } else { "no" }
    ));
    lines.push(format!(
        "tweaks: {}, debloat: {}",
        plan.tweaks.len(),
        plan.debloat.len()
    ));
    if let Some(preset) = &plan.preset {
        lines.push(format!("preset: {preset}"));
    }
    if plan.rust.enabled {
        lines.push(format!(
            "rust: enabled, {}",
            count_label(plan.rust.tools.len(), "tool", "tools")
        ));
    } else {
        lines.push("rust: disabled".to_string());
    }
    if let Some(tags) = &plan.keep_tags {
        lines.push(format!("keep tags: {}", tags.len()));
    }
    if let Some(boot) = &plan.boot_media {
        lines.push(format!("boot extras: {}", boot.extras.len()));
    }
    if let Some(multiboot) = &plan.multiboot {
        lines.push(format!(
            "multiboot: {} mode, {}",
            multiboot.mode,
            count_label(multiboot.sources.len(), "source", "sources")
        ));
    }
    lines
}

/// Impact and safety summary computed from a validated plan and config.
#[derive(Debug, Clone, Serialize)]
pub struct PlanAnalysis {
    pub safety: String,
    pub require_vm: bool,
    pub estimated_savings_mb: u64,
    pub warnings: Vec<String>,
}

impl PlanAnalysis {
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!("safety: {}", self.safety),
            format!("estimated savings: ~{} MB", self.estimated_savings_mb),
            format!("vm recommended: {}", if self.require_vm { "yes" } else { "no" }),
        ];
        for warning in &self.warnings {
            lines.push(format!("warning: {warning}"));
        }
        lines
    }
}

/// Analyze safety, footprint savings, and component breakage warnings for a plan.
pub fn analyze(plan: &Plan, config: &ConfigSet) -> PlanAnalysis {
    let preset = plan
        .preset
        .as_deref()
        .and_then(|id| config.find_preset(id));

    let safety = match preset {
        Some(p) if p.id != "custom" => p.safety.clone(),
        _ => match plan.deep.tier {
            DeepTier::T3 | DeepTier::T4 | DeepTier::T5 => "unsafe".to_string(),
            DeepTier::T2 => "caution".to_string(),
            _ if plan.profile == "extreme" => "caution".to_string(),
            _ => "safe".to_string(),
        },
    };

    let require_vm = preset.is_some_and(|p| p.require_vm)
        || matches!(plan.deep.tier, DeepTier::T3 | DeepTier::T4 | DeepTier::T5);

    let mut estimated_savings_mb = 0u64;
    let mut warnings = Vec::new();

    if plan.profile == "extreme" {
        warnings.push(
            "extreme profile stops Defender and Windows Update at boot (firewall stays on)"
                .to_string(),
        );
    }
    if require_vm {
        warnings.push("VM / snapshot testing recommended before deploying to a daily PC".to_string());
    }
    if let Some(ack) = preset.and_then(|p| p.acknowledge.as_ref()) {
        warnings.push(ack.clone());
    }

    for item in &plan.deep.items {
        if let Some(meta) = config.checklist_items.iter().find(|entry| entry.id == item.id) {
            estimated_savings_mb = estimated_savings_mb.saturating_add(meta.size_mb);
            if !meta.supports_os(&plan.image.target_os) {
                let label = if meta.name.is_empty() { &meta.id } else { &meta.name };
                warnings.push(format!(
                    "{label}: targets {:?}, not {}",
                    meta.os, plan.image.target_os
                ));
            }
            if matches!(meta.risk.as_str(), "high" | "critical") && !meta.breaks.is_empty() {
                let label = if meta.name.is_empty() { &meta.id } else { &meta.name };
                warnings.push(format!("{label}: may break {}", meta.breaks.join(", ")));
            }
        }
    }

    PlanAnalysis {
        safety,
        require_vm,
        estimated_savings_mb,
        warnings,
    }
}

/// Validate a plan against the current rules.
///
/// This is where refusal rules live in code, not only in docs.
pub fn validate(plan: &Plan) -> Result<(), PlanError> {
    // Deep tier T5 is always refused, as a plan and as an item.
    if !deep::tier_allowed(plan.deep.tier)
        || plan
            .deep
            .items
            .iter()
            .any(|item| !deep::tier_allowed(item.tier))
    {
        return Err(PlanError::RefusedDeepTierT5);
    }

    // -ResetBase is refused after a T3 batch. T4 alone is allowed.
    if plan.reset_base && !deep::reset_base_allowed(plan.deep.tier) {
        return Err(PlanError::ResetBaseRefusedAfterT3);
    }

    if plan.image.kind.is_empty() {
        return Err(PlanError::MissingImageKind);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(tier: DeepTier, reset_base: bool) -> Plan {
        Plan {
            version: "1".to_string(),
            preset: None,
            profile: "lean".to_string(),
            image: ImagePlan {
                path: "install.wim".to_string(),
                index: Some(1),
                kind: "wim".to_string(),
                target_os: "auto".to_string(),
            },
            tweaks: Vec::new(),
            debloat: Vec::new(),
            deep: DeepPlan {
                tier,
                items: Vec::new(),
            },
            rust: RustPlan {
                enabled: false,
                tools: Vec::new(),
            },
            boot_media: None,
            multiboot: None,
            keep_tags: None,
            reset_base,
        }
    }

    #[test]
    fn refuses_t5_plans() {
        let error = validate(&plan(DeepTier::T5, false)).expect_err("T5 must be refused");
        assert!(matches!(error, PlanError::RefusedDeepTierT5));
    }

    #[test]
    fn refuses_a_plan_that_holds_a_t5_item() {
        let mut plan = plan(DeepTier::T3, false);
        plan.deep.items.push(DeepItem {
            id: "bad-item".to_string(),
            tier: DeepTier::T5,
        });

        let error = validate(&plan).expect_err("a T5 item must be refused");
        assert!(matches!(error, PlanError::RefusedDeepTierT5));
    }

    #[test]
    fn allows_t4_without_reset_base() {
        assert!(validate(&plan(DeepTier::T4, false)).is_ok());
    }

    #[test]
    fn refuses_reset_base_after_t3() {
        let error = validate(&plan(DeepTier::T4, true)).expect_err("must be refused");
        assert!(matches!(error, PlanError::ResetBaseRefusedAfterT3));
    }

    #[test]
    fn allows_reset_base_up_to_t3() {
        assert!(validate(&plan(DeepTier::T3, true)).is_ok());
    }

    #[test]
    fn refuses_a_plan_without_an_image_kind() {
        let mut plan = plan(DeepTier::T1, false);
        plan.image.kind.clear();

        let error = validate(&plan).expect_err("must be refused");
        assert!(matches!(error, PlanError::MissingImageKind));
    }

    #[test]
    fn the_summary_lines_name_the_plan_fields() {
        let lines = summary_lines(&plan(DeepTier::T2, false));
        assert!(lines.contains(&"profile: lean".to_string()));
        assert!(lines.contains(&"image: install.wim (index 1, wim)".to_string()));
        assert!(lines.contains(&"deep tier: T2 with 0 items".to_string()));
        assert!(lines.contains(&"reset base: no".to_string()));
        assert!(lines.contains(&"rust: disabled".to_string()));
        assert!(!lines.iter().any(|line| line.starts_with("preset:")));
    }

    #[test]
    fn old_plans_without_reset_base_still_load() {
        let json = r#"{"version":"1","profile":"lean",
            "image":{"path":"a.wim","index":1,"kind":"wim"},
            "tweaks":[],"debloat":[],
            "deep":{"tier":"T2","items":[]},
            "rust":{"enabled":false,"tools":[]},
            "boot_media":null,"multiboot":null,"keep_tags":null}"#;

        let plan: Plan = serde_json::from_str(json).expect("old plan must load");
        assert!(!plan.reset_base);
        assert!(validate(&plan).is_ok());
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("plan is not valid JSON: {reason}")]
    Parse { reason: String },

    #[error("cannot write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("cannot encode plan: {reason}")]
    Encode { reason: String },

    #[error("Refused: deep tier T5")]
    RefusedDeepTierT5,

    #[error("Refused: -ResetBase after T3")]
    ResetBaseRefusedAfterT3,

    #[error("image kind is missing")]
    MissingImageKind,

    #[error("preset not in the config tree: {0}")]
    UnknownPreset(String),

    #[error("preset {preset} uses profile {preset_profile}, but the plan uses {profile}")]
    PresetProfileMismatch {
        preset: String,
        preset_profile: String,
        profile: String,
    },

    #[error("profile not in the config tree: {0}")]
    UnknownProfile(String),

    #[error("tweak not in the config tree: {0}")]
    UnknownTweak(String),

    #[error("debloat item not in the config tree: {0}")]
    UnknownDebloat(String),

    #[error("Rust tool not in the config tree: {0}")]
    UnknownRustTool(String),

    #[error("deep item not in the config tree: {0}")]
    UnknownDeepItem(String),

    #[error("keep tag not in the config tree: {0}")]
    UnknownKeepTag(String),

    #[error("boot extra not in the config tree: {0}")]
    UnknownBootExtra(String),

    #[error("plan version {version} does not match the config schema version {schema_version}")]
    PlanVersionMismatch {
        version: String,
        schema_version: String,
    },

    #[error("multiboot mode not supported: {0}; use separate or combined")]
    UnknownMultibootMode(String),

    #[error("multiboot source not in the config tree: {0}")]
    UnknownMultibootSource(String),

    #[error("target OS must be auto, win10 or win11: {0}")]
    UnknownTargetOs(String),
}

impl PlanError {
    /// True when a safety rule refused the plan. Every other error is bad
    /// input, so the two cases get different exit codes.
    pub fn is_refusal(&self) -> bool {
        matches!(
            self,
            PlanError::RefusedDeepTierT5 | PlanError::ResetBaseRefusedAfterT3
        )
    }
}
