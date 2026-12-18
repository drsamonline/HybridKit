//! Config load and validation.
//!
//! The config tree is the contract between the tool and the user settings.
//! This module finds the tree, reads every expected file and checks the rules
//! that must hold before the tool uses the data.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Config root directory.
pub struct ConfigRoot {
    pub path: PathBuf,
}

impl ConfigRoot {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
        }
    }

    /// List the config files this tool expects.
    pub fn expected_files(&self) -> [&'static str; 12] {
        [
            "tweaks.json",
            "debloat.json",
            "extreme.json",
            "services.json",
            "support-matrix.json",
            "rust-tools.json",
            "replacements.json",
            "checklist.json",
            "presets.json",
            "boot-media.json",
            "autounattend.xml",
            "keep-tags.json",
        ]
    }

    /// Check that the expected config files exist.
    ///
    /// This is the first validation gate. The tool should fail early
    /// if the config tree is missing, before it tries to apply anything.
    pub fn check_files(&self) -> Result<(), ConfigError> {
        for name in self.expected_files() {
            let candidate = self.path.join(name);
            if !candidate.is_file() {
                return Err(ConfigError::Missing {
                    file: name.to_string(),
                });
            }
        }
        Ok(())
    }

    /// Read every expected JSON file and check the rules.
    pub fn load(&self) -> Result<ConfigSet, ConfigError> {
        self.check_files()?;

        let presets: PresetsFile = self.read_json("presets.json")?;
        let tools: ToolsFile = self.read_json("rust-tools.json")?;
        let services: ServicesFile = self.read_json("services.json")?;
        let tags: TagsFile = self.read_json("keep-tags.json")?;
        let boot: BootMediaFile = self.read_json("boot-media.json")?;
        let checklist: ChecklistFile = self.read_json("checklist.json")?;
        let tweaks: RegSets = self.read_json("tweaks.json")?;
        let extreme: RegSets = self.read_json("extreme.json")?;
        let debloat: DebloatLists = self.read_json("debloat.json")?;
        let replacements: ReplacementsFile = self.read_json("replacements.json")?;
        let matrix: MatrixFile = self.read_json("support-matrix.json")?;
        let answer_file_has_unattend = self.read_answer_file()?;

        // Every file that declares schemaVersion must declare the same one.
        let declared = [
            ("presets.json", presets.schema_version),
            ("keep-tags.json", tags.schema_version),
            ("boot-media.json", boot.schema_version),
            ("checklist.json", checklist.schema_version),
            ("replacements.json", replacements.schema_version),
        ];
        for (file, version) in declared {
            if version != presets.schema_version {
                return Err(rule(
                    file,
                    "schemaVersion",
                    format!("is {version}; presets.json says {}", presets.schema_version),
                ));
            }
        }

        let set = ConfigSet {
            root: self.path.clone(),
            schema_version: presets.schema_version.to_string(),
            presets: presets.presets,
            rust_tools: tools.tools,
            rust_install_root: tools.install_root_default,
            keep_tags: tags.tags,
            boot_extras: boot.extras,
            protected_services: services.protected,
            cosmetic_services: services.cosmetic,
            checklist_items: checklist.items,
            tweaks,
            extreme,
            debloat,
            replacements: replacements.replacements,
            versions: matrix.versions,
            answer_file_has_unattend,
        };

        set.check()?;
        Ok(set)
    }

    /// Read `autounattend.xml` and report whether it is an answer file.
    fn read_answer_file(&self) -> Result<bool, ConfigError> {
        let name = "autounattend.xml";
        let bytes = std::fs::read(self.path.join(name)).map_err(|error| ConfigError::Parse {
            file: name.to_string(),
            reason: error.to_string(),
        })?;

        Ok(String::from_utf8_lossy(&bytes).contains("<unattend"))
    }

    fn read_json<T: for<'de> Deserialize<'de>>(&self, name: &str) -> Result<T, ConfigError> {
        let path = self.path.join(name);
        let text = std::fs::read_to_string(&path).map_err(|error| ConfigError::Parse {
            file: name.to_string(),
            reason: error.to_string(),
        })?;

        serde_json::from_str(&text).map_err(|error| ConfigError::Parse {
            file: name.to_string(),
            reason: error.to_string(),
        })
    }

    /// Find the config folder.
    ///
    /// Order: `HYBRIDKIT_CONFIG`, then `config` near the current folder,
    /// then `config` near the executable.
    pub fn discover() -> Option<ConfigRoot> {
        if let Some(path) = std::env::var_os("HYBRIDKIT_CONFIG") {
            let root = ConfigRoot::new(path);
            if root.check_files().is_ok() {
                return Some(root);
            }
        }

        if let Ok(folder) = std::env::current_dir() {
            if let Some(root) = ConfigRoot::discover_from(folder) {
                return Some(root);
            }
        }

        if let Ok(exe) = std::env::current_exe() {
            if let Some(folder) = exe.parent() {
                return ConfigRoot::discover_from(folder);
            }
        }

        None
    }

    /// Walk up from a start folder and return the first complete `config` tree.
    pub fn discover_from(start: impl AsRef<Path>) -> Option<ConfigRoot> {
        let mut folder = Some(start.as_ref());

        while let Some(current) = folder {
            let here = ConfigRoot::new(current);
            if here.check_files().is_ok() {
                return Some(here);
            }

            let candidate = ConfigRoot::new(current.join("config"));
            if candidate.check_files().is_ok() {
                return Some(candidate);
            }

            folder = current.parent();
        }

        None
    }
}

/// Everything the tool reads from the config tree.
#[derive(Debug, Clone)]
pub struct ConfigSet {
    pub root: PathBuf,
    /// The `schemaVersion` the config files declare, as text.
    pub schema_version: String,
    pub presets: Vec<Preset>,
    pub rust_tools: Vec<RustTool>,
    /// Where github release assets are staged, from `rust-tools.json`.
    pub rust_install_root: String,
    pub keep_tags: Vec<KeepTag>,
    pub boot_extras: Vec<BootExtraEntry>,
    pub protected_services: Vec<String>,
    pub cosmetic_services: Vec<String>,
    pub checklist_items: Vec<ChecklistItem>,
    /// Registry changes for the `lean` profile.
    pub tweaks: RegSets,
    /// Registry changes for the `extreme` profile.
    pub extreme: RegSets,
    /// App, feature, task and service removal lists.
    pub debloat: DebloatLists,
    pub replacements: Vec<Replacement>,
    pub versions: Vec<WindowsVersion>,
    /// True when `autounattend.xml` holds an `<unattend>` element.
    pub answer_file_has_unattend: bool,
}

impl ConfigSet {
    /// Rules that must hold before the data is used.
    ///
    /// Each check is small and starts with its file name, so an error always
    /// says which file and which entry broke.
    pub fn check(&self) -> Result<(), ConfigError> {
        check_presets(
            &self.presets,
            &self.keep_tags,
            &self.checklist_items,
            &self.debloat,
        )?;
        check_registry("tweaks.json", &self.tweaks)?;
        check_registry("extreme.json", &self.extreme)?;
        check_debloat(&self.debloat)?;
        check_protected_services(
            &self.protected_services,
            &self.tweaks,
            &self.extreme,
            &self.debloat,
        )?;
        check_replacements(&self.replacements, &self.rust_tools)?;
        check_versions(&self.versions)?;

        if !self.answer_file_has_unattend {
            return Err(rule("autounattend.xml", "root", "no <unattend> element"));
        }

        Ok(())
    }

    /// Find the best matching support matrix entry for an OS build number and
    /// optional edition name.
    pub fn match_version(&self, build: u32, edition_name: &str) -> Option<&WindowsVersion> {
        let candidates: Vec<&WindowsVersion> = self
            .versions
            .iter()
            .filter(|v| build >= v.build_min && build <= v.build_max)
            .collect();
        if let Some(exact) = candidates.iter().find(|v| {
            !v.edition_match.is_empty()
                && edition_name
                    .to_ascii_lowercase()
                    .contains(&v.edition_match.to_ascii_lowercase())
        }) {
            return Some(exact);
        }
        candidates
            .into_iter()
            .find(|v| v.edition_match.is_empty())
    }
    /// Find a preset by id.
    pub fn find_preset(&self, id: &str) -> Option<&Preset> {
        self.presets.iter().find(|preset| preset.id == id)
    }

    /// Registry hives in canonical order: `(hive_key, registry_root, entries)`.
    /// When `include_extreme` is true, `extreme.json` entries follow `tweaks.json`.
    pub fn hive_iter(&self, include_extreme: bool) -> Vec<(&'static str, &'static str, &[RegChange])> {
        let mut out = vec![
            ("software", "HKEY_LOCAL_MACHINE\\SOFTWARE", self.tweaks.software.as_slice()),
            ("system", "HKEY_LOCAL_MACHINE\\SYSTEM", self.tweaks.system.as_slice()),
            ("defaultuser", "HKEY_CURRENT_USER", self.tweaks.default_user.as_slice()),
        ];
        if include_extreme {
            out.push(("software", "HKEY_LOCAL_MACHINE\\SOFTWARE", self.extreme.software.as_slice()));
            out.push(("system", "HKEY_LOCAL_MACHINE\\SYSTEM", self.extreme.system.as_slice()));
            out.push(("defaultuser", "HKEY_CURRENT_USER", self.extreme.default_user.as_slice()));
        }
        out
    }

    /// Expand debloat group names (`apps`, `features`, `tasks`, `services`) and
    /// individual item ids into a deduplicated list of debloat item ids.
    pub fn expand_debloat<'a>(&self, choices: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let lists = self.debloat.lists();
        let mut out: Vec<String> = Vec::new();
        for choice in choices {
            let trimmed = choice.trim();
            if trimmed.is_empty() {
                continue;
            }
            let list_name = match trimmed.to_lowercase().as_str() {
                "apps" => Some("provisionedApps"),
                "features" => Some("optionalFeatures"),
                "tasks" => Some("scheduledTasks"),
                "services" => Some("services"),
                _ => None,
            };
            match list_name {
                Some(target) => {
                    if let Some((_, items)) = lists.iter().find(|(name, _)| *name == target) {
                        for item in *items {
                            if !out.contains(item) {
                                out.push(item.clone());
                            }
                        }
                    }
                }
                None => {
                    if !out.iter().any(|existing| existing == trimmed) {
                        out.push(trimmed.to_string());
                    }
                }
            }
        }
        out
    }

    /// Tool ids grouped by category, in a stable order.
    pub fn tools_per_category(&self) -> Vec<(String, Vec<String>)> {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();

        for tool in &self.rust_tools {
            match groups
                .iter_mut()
                .find(|(category, _)| category == &tool.category)
            {
                Some((_, ids)) => ids.push(tool.id.clone()),
                None => groups.push((tool.category.clone(), vec![tool.id.clone()])),
            }
        }

        groups.sort_by(|a, b| a.0.cmp(&b.0));
        groups
    }
}

/// One rule error, always with the file and the entry that broke it.
fn rule(file: &str, entry: impl Into<String>, reason: impl Into<String>) -> ConfigError {
    ConfigError::Rule {
        file: file.to_string(),
        entry: entry.into(),
        reason: reason.into(),
    }
}

fn check_presets(
    presets: &[Preset],
    keep_tags: &[KeepTag],
    checklist_items: &[ChecklistItem],
    debloat: &DebloatLists,
) -> Result<(), ConfigError> {
    let known: Vec<&str> = keep_tags.iter().map(|tag| tag.id.as_str()).collect();
    let known_items: Vec<&str> = checklist_items.iter().map(|item| item.id.as_str()).collect();
    let debloat_lists = debloat.lists();
    let known_debloat: Vec<&str> = debloat_lists
        .iter()
        .flat_map(|(_, list)| list.iter().map(String::as_str))
        .collect();
    let mut seen_ids: Vec<&str> = Vec::new();

    for preset in presets {
        if seen_ids.contains(&preset.id.as_str()) {
            return Err(rule("presets.json", &preset.id, "duplicate preset id"));
        }
        seen_ids.push(preset.id.as_str());

        if preset.deep_tier == "T5" {
            return Err(rule(
                "presets.json",
                &preset.id,
                "asks for T5, which is always refused",
            ));
        }
        if !matches!(preset.safety.as_str(), "safe" | "caution" | "unsafe") {
            return Err(rule(
                "presets.json",
                &preset.id,
                format!("unknown safety level: {}", preset.safety),
            ));
        }
        if let Some(tag) = preset.keep.iter().find(|tag| !known.contains(&tag.as_str())) {
            return Err(rule(
                "presets.json",
                &preset.id,
                format!("keeps an unknown tag: {tag}"),
            ));
        }
        if let Some(item) = preset
            .exclude
            .iter()
            .find(|item| !known_items.contains(&item.as_str()))
        {
            return Err(rule(
                "presets.json",
                &preset.id,
                format!("excludes an unknown checklist item: {item}"),
            ));
        }
        for choice in &preset.default_debloat {
            let is_group = matches!(
                choice.to_lowercase().as_str(),
                "apps" | "features" | "tasks" | "services"
            );
            if !is_group && !known_debloat.contains(&choice.as_str()) {
                return Err(rule(
                    "presets.json",
                    &preset.id,
                    format!("defaultDebloat names an unknown item: {choice}"),
                ));
            }
        }
    }

    Ok(())
}

/// Extract service name from `ControlSet001\Services\<Name>` when the change
/// disables the service (`Start = 4`).
pub fn disabled_service_name(change: &RegChange) -> Option<&str> {
    if !change.name.eq_ignore_ascii_case("Start") || change.value.as_u64() != Some(4) {
        return None;
    }
    let key = change.key.trim();
    let prefix = "ControlSet001\\Services\\";
    let rest = key.strip_prefix(prefix).or_else(|| {
        key.get(..prefix.len())
            .filter(|head| head.eq_ignore_ascii_case(prefix))
            .map(|_| &key[prefix.len()..])
    })?;
    let service = rest.split('\\').next().unwrap_or("").trim();
    if service.is_empty() {
        None
    } else {
        Some(service)
    }
}

fn check_protected_services(
    protected: &[String],
    tweaks: &RegSets,
    extreme: &RegSets,
    debloat: &DebloatLists,
) -> Result<(), ConfigError> {
    let is_protected = |name: &str| {
        protected
            .iter()
            .any(|item| item.eq_ignore_ascii_case(name))
    };

    for (file, sets) in [("tweaks.json", tweaks), ("extreme.json", extreme)] {
        for change in &sets.system {
            if let Some(svc) = disabled_service_name(change) {
                if is_protected(svc) {
                    return Err(rule(
                        file,
                        svc,
                        "protected service must never be disabled (Start=4)",
                    ));
                }
            }
        }
    }

    for svc in &debloat.services {
        if is_protected(svc) {
            return Err(rule(
                "debloat.json",
                svc,
                "protected service must never appear in debloat services",
            ));
        }
    }

    Ok(())
}

fn check_registry(file: &str, sets: &RegSets) -> Result<(), ConfigError> {
    for (index, change) in sets.all().enumerate() {
        if change.key.trim().is_empty() || change.name.trim().is_empty() {
            return Err(rule(
                file,
                change_entry(index + 1, change),
                "a registry change needs a key and a value name",
            ));
        }
    }

    Ok(())
}

/// A short name for one registry change, used in errors.
fn change_entry(number: usize, change: &RegChange) -> String {
    let key = change.key.trim();
    let name = change.name.trim();

    match (key.is_empty(), name.is_empty()) {
        (false, false) => format!("#{number} {key}\\{name}"),
        (false, true) => format!("#{number} {key}"),
        (true, false) => format!("#{number} {name}"),
        (true, true) => format!("#{number}"),
    }
}

fn check_debloat(debloat: &DebloatLists) -> Result<(), ConfigError> {
    for (list_name, list) in debloat.lists() {
        if let Some(index) = list.iter().position(|entry| entry.trim().is_empty()) {
            return Err(rule(
                "debloat.json",
                format!("{list_name}[{index}]"),
                "an empty entry is not allowed",
            ));
        }
    }

    Ok(())
}

fn check_replacements(
    replacements: &[Replacement],
    tools: &[RustTool],
) -> Result<(), ConfigError> {
    let known: Vec<&str> = tools.iter().map(|tool| tool.id.as_str()).collect();

    for replacement in replacements {
        let entry = &replacement.id;

        if !REPLACEMENT_STRATEGIES.contains(&replacement.strategy.as_str()) {
            return Err(rule(
                "replacements.json",
                entry,
                format!("unknown strategy: {}", replacement.strategy),
            ));
        }
        if !REPLACEMENT_STATUSES.contains(&replacement.status.as_str()) {
            return Err(rule(
                "replacements.json",
                entry,
                format!("unknown status: {}", replacement.status),
            ));
        }

        match replacement.tool.as_deref() {
            // A named tool must exist in the catalog, even when blocked.
            Some(tool) if !known.contains(&tool) => {
                return Err(rule(
                    "replacements.json",
                    entry,
                    format!("names an unknown tool: {tool}"),
                ));
            }
            Some(_) => {}
            // A missing tool is allowed only for a refused or a blocked entry.
            None if replacement.strategy == "unsupported" || replacement.status == "blocked" => {}
            None => {
                return Err(rule(
                    "replacements.json",
                    entry,
                    "needs a tool, unless it is unsupported or blocked",
                ));
            }
        }
    }

    Ok(())
}

fn check_versions(versions: &[WindowsVersion]) -> Result<(), ConfigError> {
    for version in versions {
        if version.build_min > version.build_max {
            return Err(rule(
                "support-matrix.json",
                &version.id,
                format!(
                    "build_min {} is above build_max {}",
                    version.build_min, version.build_max
                ),
            ));
        }
        if !matches!(version.tier.as_str(), "A" | "B" | "C") {
            return Err(rule(
                "support-matrix.json",
                &version.id,
                format!("unknown tier: {}", version.tier),
            ));
        }
    }

    Ok(())
}

/// Strategies the replacement engine may see, including the two it refuses.
const REPLACEMENT_STRATEGIES: [&str; 6] = [
    "side-by-side",
    "shortcut",
    "default-handler",
    "shell",
    "service",
    "unsupported",
];

/// Entry states. `blocked` entries never run.
const REPLACEMENT_STATUSES: [&str; 3] = ["planned", "ready", "blocked"];

/// One registry change.
#[derive(Debug, Clone, Deserialize)]
pub struct RegChange {
    pub key: String,
    pub name: String,
    #[serde(rename = "type", default)]
    pub value_type: String,
    #[serde(default)]
    pub value: serde_json::Value,
    /// Optional OS filter (`"win10"`, `"win11"`). Empty means both Windows 10 and 11.
    #[serde(default)]
    pub os: Vec<String>,
}

impl RegChange {
    /// True when this tweak applies to `target_os` (`"auto"`, `"win10"`, or `"win11"`).
    pub fn supports_os(&self, target_os: &str) -> bool {
        self.os.is_empty()
            || target_os.is_empty()
            || target_os == "auto"
            || self.os.iter().any(|entry| entry.eq_ignore_ascii_case(target_os))
    }
}

/// Registry changes for one profile, split by hive.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RegSets {
    #[serde(default)]
    pub software: Vec<RegChange>,
    #[serde(default)]
    pub system: Vec<RegChange>,
    #[serde(rename = "defaultuser", default)]
    pub default_user: Vec<RegChange>,
}

impl DebloatLists {
    /// Every removal list, with the name the file uses for it.
    pub fn lists(&self) -> [(&'static str, &[String]); 5] {
        [
            ("provisionedApps", &self.provisioned_apps),
            ("optionalFeatures", &self.optional_features),
            ("scheduledTasks", &self.scheduled_tasks),
            ("services", &self.services),
            ("keepApps", &self.keep_apps),
        ]
    }
}

impl RegSets {
    /// Every change, whatever the hive.
    pub fn all(&self) -> impl Iterator<Item = &RegChange> {
        self.software
            .iter()
            .chain(self.system.iter())
            .chain(self.default_user.iter())
    }

    pub fn len(&self) -> usize {
        self.software.len() + self.system.len() + self.default_user.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Removal lists. Items that are absent on the image are skipped.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebloatLists {
    #[serde(default)]
    pub provisioned_apps: Vec<String>,
    #[serde(default)]
    pub optional_features: Vec<String>,
    #[serde(default)]
    pub scheduled_tasks: Vec<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub keep_apps: Vec<String>,
}

/// One Windows part replaced by a tool, or refused.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Replacement {
    pub id: String,
    #[serde(default)]
    pub windows_part: String,
    #[serde(default)]
    pub windows_files: Vec<String>,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default)]
    pub plugin: Option<String>,
    pub strategy: String,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub min_build: u64,
    #[serde(default)]
    pub risk: String,
    #[serde(default)]
    pub status: String,
}

/// One Windows version in the support matrix.
#[derive(Debug, Clone, Deserialize)]
pub struct WindowsVersion {
    pub id: String,
    pub name: String,
    pub build_min: u32,
    pub build_max: u32,
    pub tier: String,
    #[serde(default)]
    pub eol: String,
    #[serde(default)]
    pub arch: Vec<String>,
    #[serde(rename = "editionMatch", default)]
    pub edition_match: String,
}

impl WindowsVersion {
    /// OS family id (`"win11"` for build >= 22000, else `"win10"`).
    pub fn os_family(&self) -> &'static str {
        if self.build_min >= 22000 {
            "win11"
        } else {
            "win10"
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub profile: String,
    #[serde(default = "default_safety")]
    pub safety: String,
    pub deep_tier: String,
    #[serde(default)]
    pub rust_profile: String,
    #[serde(default)]
    pub keep: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub default_debloat: Vec<String>,
    #[serde(default)]
    pub require_vm: bool,
    #[serde(default)]
    pub acknowledge: Option<String>,
}

fn default_safety() -> String {
    "safe".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct RustTool {
    pub id: String,
    pub name: String,
    pub category: String,
    pub risk: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub replaces: String,
    #[serde(default)]
    pub why: String,
    /// Installer name from the config: `winget`, `cargo` or `github`.
    #[serde(default)]
    pub install: String,
    #[serde(default)]
    pub winget: String,
    #[serde(rename = "crate", default)]
    pub crate_name: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub asset: String,
    /// Expected SHA-256 of the release asset, when the release data has one.
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KeepTag {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub protects: Vec<String>,
    #[serde(default)]
    pub settings: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootExtraEntry {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(rename = "sizeMB", default)]
    pub size_mb: u64,
    pub source: String,
    /// File name to look for in the boot media folder, when the catalog has one.
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub bytes: Option<u64>,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    pub id: String,
    pub tier: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub target: String,
    #[serde(rename = "sizeMB", default)]
    pub size_mb: u64,
    #[serde(default)]
    pub risk: String,
    #[serde(default)]
    pub breaks: Vec<String>,
    #[serde(default)]
    pub restore: String,
    #[serde(default)]
    /// Note: empty `os` means both Windows 10 and Windows 11.
    pub os: Vec<String>,
    #[serde(default)]
    pub note: String,
    /// A blocked item is listed only so the wizard can skip it.
    #[serde(default)]
    pub blocked: bool,
}

impl ChecklistItem {
    /// True when this checklist item applies to `target_os` (`"auto"`, `"win10"`, or `"win11"`).
    pub fn supports_os(&self, target_os: &str) -> bool {
        self.os.is_empty()
            || target_os.is_empty()
            || target_os == "auto"
            || self.os.iter().any(|entry| entry.eq_ignore_ascii_case(target_os))
    }
}

#[derive(Debug, Deserialize)]
struct PresetsFile {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    presets: Vec<Preset>,
}

#[derive(Debug, Deserialize)]
struct ToolsFile {
    #[serde(rename = "installRootDefault", default)]
    install_root_default: String,
    tools: Vec<RustTool>,
}

#[derive(Debug, Deserialize)]
struct ServicesFile {
    #[serde(default)]
    protected: Vec<String>,
    #[serde(default)]
    cosmetic: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct TagsFile {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    tags: Vec<KeepTag>,
}

#[derive(Debug, Deserialize)]
struct BootMediaFile {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    extras: Vec<BootExtraEntry>,
}

#[derive(Debug, Deserialize)]
struct ChecklistFile {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    items: Vec<ChecklistItem>,
}

#[derive(Debug, Deserialize)]
struct ReplacementsFile {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    #[serde(default)]
    replacements: Vec<Replacement>,
}

#[derive(Debug, Deserialize)]
struct MatrixFile {
    #[serde(default)]
    versions: Vec<WindowsVersion>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("Missing config file: {file}")]
    Missing { file: String },

    #[error("Config parse error in {file}: {reason}")]
    Parse { file: String, reason: String },

    #[error("{file}: {entry}: {reason}")]
    Rule {
        file: String,
        entry: String,
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real tree in the repository, not a temp folder.
    fn repo_config_root() -> ConfigRoot {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        ConfigRoot::new(path)
    }

    #[test]
    fn every_expected_file_has_an_extension() {
        let root = ConfigRoot::new("config");

        for name in root.expected_files() {
            assert!(
                name.ends_with(".json") || name.ends_with(".xml"),
                "{name} needs a file extension"
            );
        }
    }

    #[test]
    fn the_repo_config_tree_is_complete() {
        repo_config_root()
            .check_files()
            .expect("every expected config file must exist");
    }

    #[test]
    fn every_repo_config_json_parses() {
        let root = repo_config_root();

        for name in root.expected_files() {
            if !name.ends_with(".json") {
                continue;
            }
            let path = root.path.join(name);
            let text = std::fs::read_to_string(&path).expect("config file must be readable");
            serde_json::from_str::<serde_json::Value>(&text)
                .unwrap_or_else(|error| panic!("{name} is not valid JSON: {error}"));
        }
    }

    #[test]
    fn loads_the_repo_config_tree() {
        let set = repo_config_root().load().expect("the repo tree must load");

        assert!(set.presets.len() >= 7);
        assert!(set.presets.iter().any(|preset| preset.id == "safe"));
        assert!(set.rust_tools.iter().any(|tool| tool.id == "winrust"));
        assert!(!set.protected_services.is_empty());
        assert!(!set.keep_tags.is_empty());
        assert!(!set.boot_extras.is_empty());
        assert!(!set.checklist_items.is_empty());
        assert!(set.tools_per_category().iter().any(|(name, _)| name == "cli"));
        assert_eq!(set.rust_install_root, "C:\\Tools\\Rust");
        let ripgrep = set
            .rust_tools
            .iter()
            .find(|tool| tool.id == "ripgrep")
            .expect("ripgrep must exist");
        assert_eq!(ripgrep.install, "winget");
        assert_eq!(ripgrep.winget, "BurntSushi.ripgrep.MSVC");
        assert!(set.checklist_items.iter().any(|item| item.tier == "T0"));
        assert!(!set.tweaks.is_empty(), "tweaks.json must load its changes");
        assert!(!set.extreme.is_empty(), "extreme.json must load its changes");
        assert!(!set.debloat.provisioned_apps.is_empty());
        assert!(!set.replacements.is_empty());
        assert_eq!(set.versions.len(), 7);
        assert_eq!(set.schema_version, "1");
        assert!(set.answer_file_has_unattend);
    }

    #[test]
    fn a_schema_version_mismatch_names_the_file() {
        let dir = copied_tree("schema-version");
        let path = dir.join("keep-tags.json");
        let text = std::fs::read_to_string(&path).expect("read keep-tags.json");
        std::fs::write(
            &path,
            text.replacen("\"schemaVersion\": 1", "\"schemaVersion\": 2", 1),
        )
        .expect("write keep-tags.json");

        let error = ConfigRoot::new(dir)
            .load()
            .expect_err("a schemaVersion mismatch must fail the load");
        let text = error.to_string();

        assert!(text.contains("keep-tags.json"), "error: {text}");
        assert!(text.contains("schemaVersion"), "error: {text}");
    }

    /// Copy the repo tree to a temp folder, so a test can break one file.
    fn copied_tree(name: &str) -> PathBuf {
        let source = repo_config_root();
        let dir = std::env::temp_dir().join(format!("hybridkit-config-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("make temp folder");

        for file in source.expected_files() {
            std::fs::copy(source.path.join(file), dir.join(file)).expect("copy config file");
        }

        dir
    }

    #[test]
    fn a_broken_file_fails_the_load_and_names_itself() {
        for broken in [
            "tweaks.json",
            "debloat.json",
            "extreme.json",
            "replacements.json",
            "support-matrix.json",
            "autounattend.xml",
        ] {
            let dir = copied_tree(&broken.replace('.', "-"));
            std::fs::write(dir.join(broken), "{ this is not valid").expect("break the file");

            let error = ConfigRoot::new(&dir)
                .load()
                .expect_err("a broken config file must fail");
            let message = error.to_string();
            assert!(
                message.contains(broken),
                "{broken} must be named in the error, got: {message}"
            );

            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Fail the check and prove the message names the file and the entry.
    fn expect_rule(set: &ConfigSet, file: &str, entry: &str) {
        let error = set.check().expect_err("this config must be refused");
        let text = error.to_string();

        assert!(text.contains(file), "the error must name {file}: {text}");
        assert!(
            text.contains(entry),
            "the error must name the entry {entry}: {text}"
        );
    }

    #[test]
    fn every_rule_error_names_the_file_and_the_entry() {
        let base = repo_config_root().load().expect("repo tree must load");
        let replacement = base.replacements[0].id.clone();
        let version = base.versions[0].id.clone();
        let preset = base.presets[0].id.clone();

        let mut set = base.clone();
        set.presets[0].deep_tier = "T5".to_string();
        expect_rule(&set, "presets.json", &preset);

        let mut set = base.clone();
        set.presets[0].keep.push("not-a-tag".to_string());
        expect_rule(&set, "presets.json", &preset);

        let mut set = base.clone();
        set.tweaks.software[0].key.clear();
        expect_rule(&set, "tweaks.json", "#1");

        let mut set = base.clone();
        set.extreme.system[0].name.clear();
        expect_rule(&set, "extreme.json", "#1");

        let mut set = base.clone();
        set.debloat.provisioned_apps.push("  ".to_string());
        expect_rule(&set, "debloat.json", "provisionedApps[");

        let mut set = base.clone();
        set.replacements[0].tool = Some("not-a-tool".to_string());
        expect_rule(&set, "replacements.json", &replacement);

        let mut set = base.clone();
        set.replacements[0].status = "blocked".to_string();
        set.replacements[0].tool = Some("not-a-tool".to_string());
        expect_rule(&set, "replacements.json", &replacement);

        let mut set = base.clone();
        set.replacements[0].status = "ready".to_string();
        set.replacements[0].tool = None;
        expect_rule(&set, "replacements.json", &replacement);

        let mut set = base.clone();
        set.replacements[0].status = "maybe".to_string();
        expect_rule(&set, "replacements.json", &replacement);

        let mut set = base.clone();
        set.replacements[0].strategy = "teleport".to_string();
        expect_rule(&set, "replacements.json", &replacement);

        let mut set = base.clone();
        set.versions[0].build_min = 99999;
        expect_rule(&set, "support-matrix.json", &version);

        let mut set = base.clone();
        set.versions[0].tier = "D".to_string();
        expect_rule(&set, "support-matrix.json", &version);

        let mut set = base.clone();
        set.answer_file_has_unattend = false;
        expect_rule(&set, "autounattend.xml", "root");

        // Protected service in tweaks.json, extreme.json, or debloat.json must fail.
        let mut set = base.clone();
        set.tweaks.system.push(RegChange {
            key: "ControlSet001\\Services\\MpsSvc".to_string(),
            name: "Start".to_string(),
            value_type: "REG_DWORD".to_string(),
            value: serde_json::json!(4),
            os: Vec::new(),
        });
        expect_rule(&set, "tweaks.json", "MpsSvc");

        let mut set = base.clone();
        set.debloat.services.push("RpcSs".to_string());
        expect_rule(&set, "debloat.json", "RpcSs");

        // Verify support matrix matching for Win10 and Win11 builds.
        assert_eq!(
            base.match_version(19045, "Windows 10 Pro").map(|v| v.id.as_str()),
            Some("win10_1903_22H2")
        );
        assert_eq!(
            base.match_version(26100, "Windows 11 IoT Enterprise LTSC")
                .map(|v| v.id.as_str()),
            Some("win11_iot_ltsc2024")
        );
        assert_eq!(
            base.match_version(26100, "Windows 11 Pro").map(|v| v.id.as_str()),
            Some("win11_24H2_26H2")
        );
    }

    #[test]
    fn the_source_only_entry_is_blocked_in_the_repo() {
        let set = repo_config_root().load().expect("repo tree must load");
        let entry = set
            .replacements
            .iter()
            .find(|replacement| replacement.id == "settings-tweaks")
            .expect("settings-tweaks must exist");

        assert_eq!(entry.status, "blocked");
        assert_eq!(entry.tool, None, "no tool id until the catalog holds it");
    }


    #[test]
    fn finds_the_config_tree_from_a_nested_folder() {
        let start = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("nested");
        let root = ConfigRoot::discover_from(start).expect("must find the repo config");

        assert!(root.check_files().is_ok());
    }

    #[test]
    fn reports_a_missing_file() {
        let root = ConfigRoot::new("a-folder-that-does-not-exist");

        let error = root.check_files().expect_err("must fail");

        match error {
            ConfigError::Missing { file } => assert_eq!(file, "tweaks.json"),
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn reports_broken_json_with_the_file_name() {
        let dir = std::env::temp_dir().join("hybridkit-config-broken");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("make temp folder");

        let root = ConfigRoot::new(&dir);
        for name in root.expected_files() {
            std::fs::write(dir.join(name), "{}").expect("write placeholder");
        }
        std::fs::write(dir.join("presets.json"), "not json").expect("write broken file");

        let error = root.load().expect_err("broken JSON must fail");
        let message = error.to_string();
        assert!(message.contains("presets.json"), "message was: {message}");

        let _ = std::fs::remove_dir_all(dir);
    }
}
