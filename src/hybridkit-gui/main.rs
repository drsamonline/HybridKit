//! HybridKit GUI entrypoint.
//!
//! GUI framework: egui via eframe, native Windows, one binary.
//! The GUI uses the same core as the CLI and has no business rules of its own.
//!
//! Look: Windows Phone / Metro colorful square-tile desktop UI.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme;

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, RichText, Stroke};
use hybridkit_core::config::{ConfigRoot, ConfigSet};
use hybridkit_core::image::{self, ImageInfo, ImageKind};
use hybridkit_core::plan::{self, DeepTier, MultibootPlan, Plan};
use hybridkit_core::wizard::{self, WizardChoices};
use theme::{
    ACCENT, ACCENT_HOVER, BORDER, BUTTON_FACE, SECTION_AMBER, SECTION_AMBER_BG, SECTION_BLUE,
    SECTION_BLUE_BG, SECTION_GREEN, SECTION_GREEN_BG, SECTION_PURPLE, SECTION_PURPLE_BG,
    SECTION_TEAL, SECTION_TEAL_BG, STATUS_ERR, STATUS_OK, STATUS_WARN, SURFACE, TEXT, TEXT_DIM,
    WARN_BG, WINDOW,
};

/// Sentinel option keeping the preset's value.
const FROM_PRESET: &str = "(preset)";

/// The tabs of the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Inspect,
    Wizard,
    Build,
    Tools,
}

/// Deep customizer focus on Wizard Page 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeepTweaksTab {
    Components,
    Tweaks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Ready,
    Ok,
    Warn,
    Error,
}

struct HybridKitGui {
    tab: Tab,
    inspect_step: usize,
    wizard_step: usize,
    build_step: usize,
    tools_step: usize,
    config: Result<ConfigSet, String>,
    /// Image path. Inspect and Wizard share it.
    path: String,
    last_info: Option<ImageInfo>,
    // Wizard answers.
    kind: String,
    index: String,
    target_os: String,
    preset: String,
    profile_override: String,
    keep: String,
    debloat: String,
    rust_choice: String,
    extras: String,
    reset_base: bool,
    // Granular Customizer state.
    custom_mode: bool,
    deep_tweaks_tab: DeepTweaksTab,
    custom_filter: String,
    custom_tier: String,
    custom_deep: Vec<String>,
    custom_tweaks: Vec<String>,
    custom_tools: Vec<String>,
    custom_multiboot_enabled: bool,
    custom_multiboot_mode: String,
    custom_multiboot_sources: Vec<String>,
    /// Plan file. Wizard writes it; Build reads it.
    plan_path: String,
    build_dir: String,
    lines: Vec<String>,
    show_output: bool,
    status: String,
    status_kind: StatusKind,
}

/// Find and load the config tree, with a message a user can read.
fn load_config() -> Result<ConfigSet, String> {
    let root = ConfigRoot::discover().ok_or_else(|| {
        "cannot find a config folder; set HYBRIDKIT_CONFIG".to_string()
    })?;
    root.load().map_err(|error| error.to_string())
}

/// `<plan><suffix>` beside the plan file.
fn beside_plan(plan_path: &str, suffix: &str) -> String {
    let name = plan_path.strip_suffix(".json").unwrap_or(plan_path);
    format!("{name}{suffix}")
}

/// The build folder used when the user leaves it blank: `<plan>.build`.
fn default_build_dir(plan_path: &str) -> String {
    beside_plan(plan_path, ".build")
}

/// The default multiboot folder: `<plan>.multiboot`.
fn default_multiboot_dir(plan_path: &str) -> String {
    beside_plan(plan_path, ".multiboot")
}

/// Toggle an item inside a comma-separated string list.
fn toggle_csv_token(raw: &mut String, token: &str, case_sensitive: bool) {
    let mut items: Vec<String> = raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let pos = items.iter().position(|item| {
        if case_sensitive {
            item == token
        } else {
            item.eq_ignore_ascii_case(token)
        }
    });
    match pos {
        Some(idx) => {
            items.remove(idx);
        }
        None => items.push(token.to_string()),
    }
    *raw = items.join(", ");
}

fn has_csv_token(raw: &str, token: &str, case_sensitive: bool) -> bool {
    raw.split(',').map(str::trim).any(|item| {
        if case_sensitive {
            item == token
        } else {
            item.eq_ignore_ascii_case(token)
        }
    })
}

fn toggle_vec_item(list: &mut Vec<String>, item: &str) {
    if let Some(pos) = list.iter().position(|x| x == item) {
        list.remove(pos);
    } else {
        list.push(item.to_string());
    }
}

fn safety_badge(safety: &str) -> (&'static str, Color32) {
    match safety {
        "safe" => ("[SAFE]", STATUS_OK),
        "caution" => ("[CAUTION]", STATUS_WARN),
        "unsafe" => ("[UNSAFE]", STATUS_ERR),
        _ => ("[INFO]", TEXT_DIM),
    }
}

fn target_os_label(os: &str) -> &'static str {
    match os {
        "win10" => "Windows 10",
        "win11" => "Windows 11",
        _ => "Auto (Win 10 & 11)",
    }
}

impl Default for HybridKitGui {
    fn default() -> Self {
        let config = load_config();
        let preset = match &config {
            Ok(set) => wizard::default_preset(set),
            Err(_) => String::new(),
        };

        let mut gui = Self {
            tab: Tab::Inspect,
            inspect_step: 0,
            wizard_step: 0,
            build_step: 0,
            tools_step: 0,
            config,
            path: String::new(),
            last_info: None,
            kind: "iso".to_string(),
            index: String::new(),
            target_os: "auto".to_string(),
            preset,
            profile_override: FROM_PRESET.to_string(),
            keep: String::new(),
            debloat: String::new(),
            rust_choice: FROM_PRESET.to_string(),
            extras: String::new(),
            reset_base: false,
            custom_mode: false,
            deep_tweaks_tab: DeepTweaksTab::Components,
            custom_filter: String::new(),
            custom_tier: "T2".to_string(),
            custom_deep: Vec::new(),
            custom_tweaks: Vec::new(),
            custom_tools: Vec::new(),
            custom_multiboot_enabled: false,
            custom_multiboot_mode: "separate".to_string(),
            custom_multiboot_sources: Vec::new(),
            plan_path: "plan.json".to_string(),
            build_dir: String::new(),
            lines: vec!["Choose an ISO, WIM or ESD file, then click Inspect.".to_string()],
            show_output: true,
            status: "Ready".to_string(),
            status_kind: StatusKind::Ready,
        };
        gui.sync_custom_from_preset(false);
        gui
    }
}

impl HybridKitGui {
    fn set_ok(&mut self, status: impl Into<String>, lines: Vec<String>) {
        self.lines = lines;
        self.status = status.into();
        self.status_kind = StatusKind::Ok;
    }

    fn set_warn(&mut self, status: impl Into<String>, lines: Vec<String>) {
        self.lines = lines;
        self.status = status.into();
        self.status_kind = StatusKind::Warn;
    }

    fn fail(&mut self, status: &str, message: String) {
        self.lines = vec![message];
        self.status = status.to_string();
        self.status_kind = StatusKind::Error;
    }

    /// Populate customizer state from the currently selected preset, target OS,
    /// and optional profile/tier overrides.
    fn sync_custom_from_preset(&mut self, use_current_tier: bool) {
        let Ok(config) = &self.config else {
            return;
        };
        let profile_ovr = if self.profile_override == FROM_PRESET {
            None
        } else {
            Some(self.profile_override.as_str())
        };
        let tier_ovr = if use_current_tier {
            DeepTier::parse(&self.custom_tier)
        } else {
            None
        };
        let extra_keep = wizard::parse_list(&self.keep);
        if let Ok(defaults) = wizard::resolve_defaults(
            &self.preset,
            profile_ovr,
            tier_ovr,
            &extra_keep,
            &self.target_os,
            config,
        ) {
            self.custom_tier = defaults.tier.label().to_string();
            self.custom_deep = defaults.deep_items;
            self.custom_tweaks = defaults.tweaks;
            self.custom_tools = if self.rust_choice == FROM_PRESET {
                defaults.rust_tools
            } else {
                wizard::tools_for_rust_profile(&self.rust_choice, config)
                    .unwrap_or(defaults.rust_tools)
            };
            if !use_current_tier {
                self.debloat = defaults.debloat_items.join(", ");
            }
        }
    }

    fn set_rust_choice(&mut self, choice: &str) {
        self.rust_choice = choice.to_string();
        let Ok(config) = &self.config else {
            return;
        };
        let effective = if choice == FROM_PRESET {
            config
                .find_preset(&self.preset)
                .map(|p| {
                    if p.rust_profile.is_empty() {
                        "none"
                    } else {
                        p.rust_profile.as_str()
                    }
                })
                .unwrap_or("none")
        } else {
            choice
        };
        if let Ok(list) = wizard::tools_for_rust_profile(effective, config) {
            self.custom_tools = list;
        }
    }

    fn inspect(&mut self) {
        let path = self.path.trim().to_string();

        if path.is_empty() {
            self.last_info = None;
            self.fail("No file chosen", "Choose a file first.".to_string());
            return;
        }

        match image::probe(&path) {
            Ok(info) => {
                let kind_str = match info.kind {
                    ImageKind::Iso => "iso",
                    ImageKind::Wim => "wim",
                    ImageKind::Esd => "esd",
                };
                self.kind = kind_str.to_string();
                let mut summary = info.summary();
                if let Ok(cfg) = &self.config {
                    for ed in &info.editions {
                        if let Some(build) = ed.build_number() {
                            if let Some(ver) = cfg.match_version(build, &ed.name) {
                                summary.push(format!(
                                    "    matrix match (edition {}): {} [tier {}, eol {}, os {}]",
                                    ed.index,
                                    ver.id,
                                    ver.tier,
                                    ver.eol,
                                    ver.os_family()
                                ));
                            }
                        }
                    }
                }
                self.last_info = Some(info);
                self.inspect_step = 1;
                self.set_ok(format!("Inspected {path}"), summary);
            }
            Err(error) => {
                self.last_info = None;
                self.fail("Inspection failed", format!("Cannot inspect this file: {error}"));
            }
        }
    }

    fn use_edition_in_wizard(&mut self, edition_index: u32) {
        if let Some(info) = &self.last_info {
            self.kind = match info.kind {
                ImageKind::Iso => "iso",
                ImageKind::Wim => "wim",
                ImageKind::Esd => "esd",
            }
            .to_string();
            if let Some(ed) = info.editions.iter().find(|e| e.index == edition_index) {
                if let Some(os) = ed.os_family() {
                    self.target_os = os.to_string();
                    self.sync_custom_from_preset(self.custom_mode);
                }
            }
        }
        self.index = edition_index.to_string();
        self.tab = Tab::Wizard;
        self.wizard_step = 1;
        self.status = format!(
            "Wizard targeted edition {edition_index} ({})",
            target_os_label(&self.target_os)
        );
        self.status_kind = StatusKind::Ok;
    }

    /// Ask Windows for an image file; optionally switch to Inspect and probe.
    fn browse(&mut self, switch_to_inspect: bool) {
        let chosen = rfd::FileDialog::new()
            .set_title("Choose an ISO, WIM or ESD file")
            .add_filter("Windows images", &["iso", "wim", "esd"])
            .add_filter("All files", &["*"])
            .pick_file();

        if let Some(path) = chosen {
            self.path = path.display().to_string();
            if switch_to_inspect {
                self.tab = Tab::Inspect;
                self.inspect();
            } else {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let lower = ext.to_ascii_lowercase();
                    if wizard::TARGET_KINDS.contains(&lower.as_str()) {
                        self.kind = lower;
                    }
                }
                self.status = format!("Selected image {}", self.path);
                self.status_kind = StatusKind::Ok;
            }
        }
    }

    /// Choose the plan file to read in Build or Wizard.
    fn browse_plan(&mut self) -> bool {
        let chosen = rfd::FileDialog::new()
            .set_title("Choose a plan file")
            .add_filter("Plan JSON", &["json"])
            .add_filter("All files", &["*"])
            .pick_file();

        if let Some(path) = chosen {
            self.plan_path = path.display().to_string();
            true
        } else {
            false
        }
    }

    /// Choose where the wizard writes the plan file.
    fn browse_plan_save(&mut self) {
        let name = PathBuf::from(self.plan_path.trim())
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "plan.json".to_string());
        let chosen = rfd::FileDialog::new()
            .set_title("Choose where to write the plan")
            .add_filter("Plan JSON", &["json"])
            .set_file_name(name)
            .save_file();

        if let Some(path) = chosen {
            self.plan_path = path.display().to_string();
        }
    }

    /// Choose the build folder.
    fn browse_build_dir(&mut self) {
        let chosen = rfd::FileDialog::new()
            .set_title("Choose the build folder")
            .pick_folder();

        if let Some(path) = chosen {
            self.build_dir = path.display().to_string();
        }
    }

    /// Load an existing plan file into the Wizard & Customizer for editing.
    fn load_plan_into_wizard(&mut self) {
        let (plan, _) = match self.checked_plan() {
            Ok(pair) => pair,
            Err(message) => {
                self.fail("Load plan failed", message);
                return;
            }
        };

        self.path = plan.image.path.clone();
        self.kind = plan.image.kind.clone();
        self.index = plan.image.index.map(|i| i.to_string()).unwrap_or_default();
        self.target_os = plan.image.target_os.clone();
        self.preset = plan.preset.clone().unwrap_or_else(|| "custom".to_string());
        self.profile_override = plan.profile.clone();
        self.keep = plan
            .keep_tags
            .as_ref()
            .map(|v| v.join(", "))
            .unwrap_or_default();
        self.debloat = plan.debloat.join(", ");
        self.extras = plan
            .boot_media
            .as_ref()
            .map(|b| b.extras.join(", "))
            .unwrap_or_default();
        self.reset_base = plan.reset_base;
        self.custom_mode = true;
        self.custom_tier = plan.deep.tier.label().to_string();
        self.custom_deep = plan.deep.items.iter().map(|i| i.id.clone()).collect();
        self.custom_tweaks = plan.tweaks.clone();
        self.rust_choice = if !plan.rust.enabled {
            "none".to_string()
        } else {
            FROM_PRESET.to_string()
        };
        self.custom_tools = if plan.rust.enabled {
            plan.rust.tools.clone()
        } else {
            Vec::new()
        };
        if let Some(mb) = &plan.multiboot {
            self.custom_multiboot_enabled = true;
            self.custom_multiboot_mode = mb.mode.clone();
            self.custom_multiboot_sources = mb.sources.clone();
        } else {
            self.custom_multiboot_enabled = false;
            self.custom_multiboot_sources.clear();
        }
        self.tab = Tab::Wizard;
        self.wizard_step = 6;
        let mut lines = vec![format!("Loaded plan into Wizard: {}", self.plan_path.trim())];
        lines.extend(plan::summary_lines(&plan));
        self.set_ok("Plan loaded into Wizard", lines);
    }

    /// Build and validate an in-memory plan from current wizard answers.
    fn build_checked_wizard_plan(&self) -> Result<(Plan, &ConfigSet), String> {
        let config = self
            .config
            .as_ref()
            .map_err(|error| format!("Config error: {error}"))?;

        if self.path.trim().is_empty() {
            return Err("the image path is empty".to_string());
        }

        let index = wizard::index_for(&self.kind, &self.index)?;
        let use_custom = self.custom_mode || self.preset == "custom";
        let multiboot = if self.custom_multiboot_enabled {
            Some(MultibootPlan {
                mode: self.custom_multiboot_mode.clone(),
                sources: self.custom_multiboot_sources.clone(),
            })
        } else {
            None
        };

        let choices = WizardChoices {
            kind: self.kind.clone(),
            path: self.path.trim().to_string(),
            index,
            preset: self.preset.clone(),
            keep: wizard::parse_list(&self.keep),
            rust: if self.rust_choice == FROM_PRESET {
                None
            } else {
                Some(self.rust_choice.clone())
            },
            boot_extras: wizard::parse_list(&self.extras),
            debloat: wizard::parse_names(&self.debloat),
            profile: if self.profile_override == FROM_PRESET {
                None
            } else {
                Some(self.profile_override.clone())
            },
            reset_base: self.reset_base,
            tier: if use_custom {
                DeepTier::parse(&self.custom_tier)
            } else {
                None
            },
            deep_items: if use_custom {
                Some(self.custom_deep.clone())
            } else {
                None
            },
            tweaks: if use_custom {
                Some(self.custom_tweaks.clone())
            } else {
                None
            },
            rust_tools: if use_custom {
                Some(self.custom_tools.clone())
            } else {
                None
            },
            multiboot,
            target_os: Some(self.target_os.clone()),
        };

        let plan = wizard::build_plan(&choices, config).map_err(|e| e.to_string())?;
        plan::validate(&plan)
            .and_then(|()| plan::validate_ids(&plan, config))
            .map_err(|error| format!("{error}; no plan written"))?;

        Ok((plan, config))
    }

    fn preview_wizard_plan(&mut self) {
        let (plan, config) = match self.build_checked_wizard_plan() {
            Ok(pair) => pair,
            Err(message) => {
                self.fail("Plan preview failed", message);
                return;
            }
        };
        let mut lines = vec!["Plan preview (not written to disk yet):".to_string()];
        lines.extend(plan::summary_lines(&plan));
        lines.extend(plan::analyze(&plan, config).lines());
        self.set_ok("Plan preview ready", lines);
    }

    /// Make a plan from the wizard answers, check it, and write it.
    fn make_plan(&mut self) -> bool {
        let (plan, config) = match self.build_checked_wizard_plan() {
            Ok(pair) => pair,
            Err(message) => {
                self.fail("The plan was not made", message);
                return false;
            }
        };

        let out = self.plan_path.trim().to_string();
        if out.is_empty() {
            self.fail("The plan was not made", "the plan path is empty".to_string());
            return false;
        }
        if let Err(error) = plan::write_plan(&plan, &out) {
            self.fail("The plan was not made", error.to_string());
            return false;
        }

        let mut lines = vec![format!("Plan written: {out}")];
        lines.extend(plan::summary_lines(&plan));
        lines.extend(plan::analyze(&plan, config).lines());
        self.set_ok(format!("Plan written: {out}"), lines);
        true
    }

    fn make_and_build(&mut self) {
        if self.make_plan() {
            self.build();
        }
    }

    /// Read the plan file and run the same checks as the CLI.
    fn checked_plan(&self) -> Result<(Plan, ConfigSet), String> {
        let config = self
            .config
            .clone()
            .map_err(|error| format!("Config error: {error}"))?;
        let plan_path = self.plan_path.trim();
        if plan_path.is_empty() {
            return Err("the plan path is empty".to_string());
        }
        let plan = plan::read_plan(plan_path).map_err(|error| error.to_string())?;
        plan::validate(&plan)
            .and_then(|()| plan::validate_ids(&plan, &config))
            .map_err(|error| error.to_string())?;
        Ok((plan, config))
    }

    fn validate_plan(&mut self) {
        let (plan, config) = match self.checked_plan() {
            Ok(value) => value,
            Err(message) => {
                self.fail("Plan validation failed", message);
                return;
            }
        };
        let mut lines = vec![format!("Plan valid: {}", self.plan_path.trim())];
        lines.extend(plan::summary_lines(&plan));
        lines.extend(plan::analyze(&plan, &config).lines());
        self.set_ok("Plan valid", lines);
    }

    /// Read the plan, check it, and carry out its steps into a build folder.
    fn build(&mut self) {
        let (plan, config) = match self.checked_plan() {
            Ok(value) => value,
            Err(message) => {
                self.fail("Build failed", message);
                return;
            }
        };

        let out_dir = self.resolved_build_dir();
        let report = match hybridkit_core::build::run(&plan, &config, &out_dir) {
            Ok(report) => report,
            Err(error) => {
                self.fail("Build failed", error.to_string());
                return;
            }
        };

        self.set_ok(
            format!("Built in {}", report.out_dir.display()),
            hybridkit_core::build::report_lines(&report),
        );
    }

    fn verify_build(&mut self) {
        let out_dir = self.resolved_build_dir();
        match hybridkit_core::build::verify_build_dir(&out_dir) {
            Ok(lines) => self.set_ok(format!("Verified {}", out_dir.display()), lines),
            Err(error) => self.fail("Verify failed", error.to_string()),
        }
    }

    fn resolved_build_dir(&self) -> PathBuf {
        if self.build_dir.trim().is_empty() {
            PathBuf::from(default_build_dir(self.plan_path.trim()))
        } else {
            PathBuf::from(self.build_dir.trim())
        }
    }

    /// Show the Rust tool catalog from the config tree.
    fn rust_tools(&mut self) {
        match &self.config {
            Ok(config) => {
                self.set_ok(
                    "Rust tools listed",
                    hybridkit_core::rust_tools::catalog_lines(config),
                );
            }
            Err(error) => self.fail("Rust tools failed", format!("Config error: {error}")),
        }
    }

    /// Preview the Rust install steps for the plan file. Runs nothing.
    fn rust_install_preview(&mut self) {
        let (plan, config) = match self.checked_plan() {
            Ok(value) => value,
            Err(message) => {
                self.fail("Install preview failed", message);
                return;
            }
        };

        match hybridkit_core::rust_tools::install_steps(&plan, &config) {
            Ok(steps) => {
                let mut lines = hybridkit_core::rust_tools::plan_lines(&plan, &config);
                lines.extend(hybridkit_core::rust_tools::install_lines(&steps));
                lines.push(
                    "Nothing was run. Run `hybridkit-cli rust <plan.json> --install` to install."
                        .to_string(),
                );
                self.set_ok("Install steps listed", lines);
            }
            Err(error) => self.fail("Install preview failed", error.to_string()),
        }
    }

    /// Show the boot extra catalog from the config tree.
    fn boot_media(&mut self) {
        match &self.config {
            Ok(config) => {
                self.set_ok(
                    "Boot media listed",
                    hybridkit_core::bootmedia::catalog_lines(config),
                );
            }
            Err(error) => self.fail("Boot media failed", format!("Config error: {error}")),
        }
    }

    fn checklist_catalog(&mut self) {
        let Ok(config) = &self.config else {
            self.fail("Checklist failed", "Config error".to_string());
            return;
        };
        let mut lines = vec![format!(
            "Deep removal checklist ({} items):",
            config.checklist_items.len()
        )];
        for item in &config.checklist_items {
            let blocked = if item.blocked { " [BLOCKED]" } else { "" };
            let os = if item.os.is_empty() {
                "win10/11".to_string()
            } else {
                item.os.join("/")
            };
            lines.push(format!(
                "  {:<20}{:<4}{:>5} MB  {:<12}{:<9}{}{}",
                item.id, item.tier, item.size_mb, os, item.risk, item.name, blocked
            ));
        }
        self.set_ok("Checklist listed", lines);
    }

    fn replacements_catalog(&mut self) {
        let Ok(config) = &self.config else {
            self.fail("Replacements failed", "Config error".to_string());
            return;
        };
        let mut lines = vec![format!(
            "Windows replacements ({} entries):",
            config.replacements.len()
        )];
        for entry in &config.replacements {
            lines.push(format!(
                "  {:<22}{:<16}{:<14}{:<9}{}",
                entry.id,
                entry.strategy,
                entry.tool.as_deref().unwrap_or("-"),
                entry.status,
                entry.windows_part
            ));
        }
        self.set_ok("Replacements listed", lines);
    }

    fn matrix_catalog(&mut self) {
        let Ok(config) = &self.config else {
            self.fail("Support matrix failed", "Config error".to_string());
            return;
        };
        let mut lines = vec![format!(
            "Windows support matrix ({} versions):",
            config.versions.len()
        )];
        for v in &config.versions {
            lines.push(format!(
                "  {:<22} {}-{}  tier {}  {:<6} eol {}  {}",
                v.id,
                v.build_min,
                v.build_max,
                v.tier,
                v.os_family(),
                v.eol,
                v.name
            ));
        }
        self.set_ok("Support matrix listed", lines);
    }

    fn presets_catalog(&mut self) {
        let Ok(config) = &self.config else {
            self.fail("Presets failed", "Config error".to_string());
            return;
        };
        let mut lines = vec![format!("Presets ({} configured):", config.presets.len())];
        for p in &config.presets {
            lines.push(format!(
                "  {:<13} {:<8} {:<4} {:<8} {}",
                p.id, p.profile, p.deep_tier, p.safety, p.name
            ));
        }
        self.set_ok("Presets listed", lines);
    }

    fn verify_boot_media(&mut self) {
        let (plan, config) = match self.checked_plan() {
            Ok(value) => value,
            Err(message) => {
                self.fail("Media verify failed", message);
                return;
            }
        };
        let folder = PathBuf::from("bootmedia");
        let lines = hybridkit_core::bootmedia::verify_lines(&plan, &config, &folder);
        let has_mismatch = lines.iter().any(|l| l.contains("MISMATCH"));
        if has_mismatch {
            self.set_warn("Boot media hash/size mismatch", lines);
        } else {
            self.set_ok("Boot media checked", lines);
        }
    }

    /// Measure the image path from Inspect or Wizard.
    fn measure_image(&mut self) {
        let path = self.path.trim().to_string();
        if path.is_empty() {
            self.fail("Measure failed", "Choose a file first.".to_string());
            return;
        }

        match image::measure(&path) {
            Ok(report) => {
                self.set_ok(format!("Measured {path}"), report.lines());
            }
            Err(error) => self.fail("Measure failed", error.to_string()),
        }
    }

    /// Stage the multiboot lines of the plan file into `<plan>.multiboot`.
    fn stage_multiboot(&mut self) {
        let (plan, config) = match self.checked_plan() {
            Ok(value) => value,
            Err(message) => {
                self.fail("Multiboot failed", message);
                return;
            }
        };

        let out_dir = PathBuf::from(default_multiboot_dir(self.plan_path.trim()));
        match hybridkit_core::multiboot::run(&plan, &config, &out_dir) {
            Ok(report) => {
                let mut lines = report.lines;
                lines.push(format!("Multiboot folder: {}", report.out_dir.display()));
                lines.push(format!("File: {}", report.file.display()));
                let status = format!("Multiboot staged in {}", report.out_dir.display());
                self.set_ok(status, lines);
            }
            Err(error) => self.fail("Multiboot failed", error.to_string()),
        }
    }

    /// Run the internal checks against the config tree.
    fn run_checks(&mut self) {
        let config = match &self.config {
            Ok(config) => config,
            Err(error) => {
                self.fail("Checks failed", format!("Config error: {error}"));
                return;
            }
        };

        let checks = hybridkit_core::selftest::run(config);
        let failed = checks.iter().filter(|check| !check.ok).count();
        let lines = checks.iter().map(|check| check.line()).collect();
        if failed == 0 {
            self.set_ok(format!("{} checks passed", checks.len()), lines);
        } else {
            self.lines = lines;
            self.status = format!("{} of {} checks failed", failed, checks.len());
            self.status_kind = StatusKind::Error;
        }
    }

    fn run_doctor(&mut self) {
        let items = hybridkit_core::doctor::run(self.config.as_ref().ok());
        let warns = items.iter().filter(|d| !d.ok).count();
        let lines = items.iter().map(|d| d.line()).collect();
        if warns == 0 {
            self.set_ok("All host diagnostics OK", lines);
        } else {
            self.set_warn(format!("{warns} diagnostic warning(s)"), lines);
        }
    }

    fn open_folder(&mut self, path: &Path, label: &str) {
        if !path.is_dir() {
            self.fail(
                "Folder missing",
                format!("{label} folder does not exist yet: {}", path.display()),
            );
            return;
        }
        match std::process::Command::new("explorer.exe").arg(path).spawn() {
            Ok(_) => self.set_ok(
                format!("Opened {label} folder"),
                vec![format!("Opened in Explorer: {}", path.display())],
            ),
            Err(err) => self.fail("Open failed", format!("Cannot open Explorer: {err}")),
        }
    }
}

/// Windows Phone / Metro colorful square tile box: solid colored header
/// strip with white uppercase title, crisp border, and bright body surface.
fn section_box(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    accent: Color32,
    header_tint: Color32,
    add: impl FnOnce(&mut egui::Ui),
) {
    let _ = header_tint;
    egui::Frame::none()
        .fill(SURFACE)
        .stroke(Stroke::new(1.5_f32, accent))
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Solid Metro tile header bar with white text
            egui::Frame::none()
                .fill(accent)
                .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(title.to_ascii_uppercase())
                                .strong()
                                .size(13.0)
                                .color(SURFACE),
                        );
                        if !subtitle.is_empty() {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(subtitle)
                                            .color(Color32::from_rgb(0xEB, 0xF2, 0xFA))
                                            .small(),
                                    );
                                },
                            );
                        }
                    });
                });

            // Square white content body with generous margin and wrapped text
            egui::Frame::none()
                .fill(SURFACE)
                .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    add(ui);
                });
        });
    ui.add_space(8.0);
}

/// Tinted Metro callout strip inside a tile card.
fn tint_strip(ui: &mut egui::Ui, bg: Color32, accent: Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, accent))
        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            add(ui);
        });
}

/// Classic warning info bar inside a Metro tile.
fn info_bar(ui: &mut egui::Ui, text: &str, accent: Color32) {
    tint_strip(ui, WARN_BG, accent, |ui| {
        ui.label(RichText::new(text).color(TEXT).small());
    });
}

/// Standard neutral square button.
fn button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(text).min_size(egui::vec2(84.0, 26.0)))
}

/// Primary solid Metro accent button.
fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(SURFACE))
        .fill(ACCENT)
        .stroke(Stroke::new(1.0_f32, ACCENT_HOVER))
        .min_size(egui::vec2(96.0, 26.0));
    ui.add(btn)
}

/// Windows Phone colorful Metro navigation tile button.
fn metro_nav_tile(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    accent: Color32,
    tint_bg: Color32,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width();
    let height = 52.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if selected {
            accent
        } else if response.hovered() {
            tint_bg
        } else {
            SURFACE
        };
        let border_col = if selected || response.hovered() {
            accent
        } else {
            BORDER
        };
        painter.rect_filled(rect, 0.0, bg);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.5_f32, border_col));

        // 4px vivid Metro color stripe across the top when inactive
        if !selected {
            painter.rect_filled(
                egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.min.y + 4.0)),
                0.0,
                accent,
            );
        }

        let title_col = if selected { SURFACE } else { TEXT };
        let sub_col = if selected {
            Color32::from_rgb(0xEB, 0xF2, 0xFA)
        } else {
            TEXT_DIM
        };

        painter.text(
            egui::pos2(rect.min.x + 10.0, rect.min.y + 12.0),
            egui::Align2::LEFT_TOP,
            title,
            egui::FontId::proportional(13.5),
            title_col,
        );
        painter.text(
            egui::pos2(rect.min.x + 10.0, rect.min.y + 30.0),
            egui::Align2::LEFT_TOP,
            subtitle,
            egui::FontId::proportional(11.5),
            sub_col,
        );
    }

    response
}

/// Square segmented toggle button inside a Metro tile.
fn seg_button(ui: &mut egui::Ui, label: &str, selected: bool, accent: Color32) -> egui::Response {
    let fill = if selected { accent } else { BUTTON_FACE };
    let stroke = if selected { accent } else { BORDER };
    let text = if selected {
        RichText::new(label).strong().color(SURFACE).small()
    } else {
        RichText::new(label).color(TEXT).small()
    };
    ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .min_size(egui::vec2(62.0, 24.0)),
    )
}

/// Horizontal Metro substage stepper bar inside any main stage.
fn substage_bar(
    ui: &mut egui::Ui,
    steps: &[&str],
    current: &mut usize,
    accent: Color32,
    tint_bg: Color32,
) {
    ui.columns(steps.len(), |cols| {
        for (idx, label) in steps.iter().enumerate() {
            let col = &mut cols[idx];
            let active = *current == idx;
            let done = idx < *current;
            let fill = if active {
                accent
            } else if done {
                tint_bg
            } else {
                SURFACE
            };
            let stroke = if active || done { accent } else { BORDER };
            let text_col = if active { SURFACE } else { TEXT };
            let prefix = if done { "[done] " } else { "" };
            let btn = egui::Button::new(
                RichText::new(format!("{prefix}{label}"))
                    .strong()
                    .small()
                    .color(text_col),
            )
            .fill(fill)
            .stroke(Stroke::new(1.2_f32, stroke))
            .min_size(egui::vec2(col.available_width(), 28.0));
            if col
                .add(btn)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *current = idx;
            }
        }
    });
    ui.add_space(8.0);
}

/// Consistent Back / Step Counter / Next footer for multipage flows.
fn step_footer(ui: &mut egui::Ui, steps: &[&str], current: &mut usize, accent: Color32) {
    ui.add_space(4.0);
    egui::Frame::none()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        *current > 0,
                        egui::Button::new("< Back").min_size(egui::vec2(92.0, 26.0)),
                    )
                    .clicked()
                {
                    *current -= 1;
                }

                ui.add_space(8.0);
                let title = steps.get(*current).copied().unwrap_or("");
                ui.label(
                    RichText::new(format!("Page {} of {}  —  {title}", *current + 1, steps.len()))
                        .color(TEXT_DIM)
                        .small(),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if *current + 1 < steps.len() {
                        let next_title = steps[*current + 1];
                        let btn = egui::Button::new(
                            RichText::new(format!("Next: {next_title} >"))
                                .strong()
                                .color(SURFACE),
                        )
                        .fill(accent)
                        .stroke(Stroke::new(1.0_f32, accent))
                        .min_size(egui::vec2(148.0, 26.0));
                        if ui.add(btn).clicked() {
                            *current += 1;
                        }
                    }
                });
            });
        });
}

/// Selectable Windows Phone live-tile card with title + helper description.
fn metro_choice_card(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    selected: bool,
    accent: Color32,
    tint_bg: Color32,
) -> egui::Response {
    let fill = if selected { tint_bg } else { SURFACE };
    let border = if selected { accent } else { BORDER };
    let resp = egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, border))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.horizontal(|ui| {
                let marker = if selected { "[SELECTED] " } else { "" };
                ui.label(
                    RichText::new(format!("{marker}{title}"))
                        .strong()
                        .color(if selected { accent } else { TEXT }),
                );
            });
            ui.label(RichText::new(desc).color(TEXT_DIM).small());
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp
}

/// Large Windows Phone square action tile for the Tools stage.
fn action_tile(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    accent: Color32,
    tint_bg: Color32,
) -> egui::Response {
    let resp = egui::Frame::none()
        .fill(tint_bg)
        .stroke(Stroke::new(1.5_f32, accent))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.label(RichText::new(title).strong().color(accent));
            ui.label(RichText::new(desc).color(TEXT_DIM).small());
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.add_space(6.0);
    resp
}

impl eframe::App for HybridKitGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 1. Menu Bar
        egui::TopBottomPanel::top("menu")
            .frame(
                egui::Frame::none()
                    .fill(WINDOW)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(6.0, 3.0)),
            )
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("Open image...").clicked() {
                            ui.close_menu();
                            self.browse(true);
                        }
                        if ui.button("Load plan into Wizard...").clicked() {
                            ui.close_menu();
                            if self.browse_plan() {
                                self.load_plan_into_wizard();
                            }
                        }
                        ui.separator();
                        if ui.button("Exit").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                    ui.menu_button("View", |ui| {
                        ui.checkbox(&mut self.show_output, "Show Live Output Panel");
                    });
                    ui.menu_button("Help", |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} {}",
                                hybridkit_core::tool_name(),
                                hybridkit_core::tool_version()
                            ))
                            .strong(),
                        );
                        ui.label("Windows 10 & Windows 11 Image Customizer");
                        ui.separator();
                        ui.label(format!("Author: {}", hybridkit_core::tool_author()));
                        ui.hyperlink_to(
                            hybridkit_core::tool_website_display(),
                            hybridkit_core::tool_website(),
                        );
                    });
                });
            });

        // 2. Bottom Status Bar
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::none()
                    .fill(WINDOW)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(10.0, 5.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (tag, color) = match self.status_kind {
                        StatusKind::Ready => ("[READY]", TEXT_DIM),
                        StatusKind::Ok => ("[OK]", STATUS_OK),
                        StatusKind::Warn => ("[WARN]", STATUS_WARN),
                        StatusKind::Error => ("[ERR]", STATUS_ERR),
                    };
                    ui.label(RichText::new(tag).color(color).strong().small());
                    ui.label(RichText::new(&self.status).color(TEXT_DIM));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let toggle_label = if self.show_output {
                            "Hide Log"
                        } else {
                            "Show Log"
                        };
                        let log_btn = egui::Button::new(
                            RichText::new(format!(
                                "{toggle_label} ({})",
                                self.lines.len()
                            ))
                            .small(),
                        );
                        if ui.add(log_btn).clicked() {
                            self.show_output = !self.show_output;
                        }
                    });
                });
            });

        // 3. Collapsible / Hideable Side-by-Side Live Output Panel on the Right
        if self.show_output {
            egui::SidePanel::right("output_panel")
                .resizable(true)
                .default_width(350.0)
                .min_width(250.0)
                .max_width(540.0)
                .frame(
                    egui::Frame::none()
                        .fill(WINDOW)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .inner_margin(egui::Margin::same(10.0)),
                )
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.5_f32, SECTION_GREEN))
                        .inner_margin(egui::Margin::ZERO)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height((ui.available_height() - 2.0).max(160.0));

                            // Metro Green Tile Header
                            egui::Frame::none()
                                .fill(SECTION_GREEN)
                                .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("LIVE OUTPUT")
                                                .strong()
                                                .size(13.0)
                                                .color(SURFACE),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button("Hide").clicked() {
                                                    self.show_output = false;
                                                }
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} line(s)",
                                                        self.lines.len()
                                                    ))
                                                    .color(Color32::from_rgb(0xEB, 0xF2, 0xFA))
                                                    .small(),
                                                );
                                            },
                                        );
                                    });
                                });

                            egui::Frame::none()
                                .fill(SURFACE)
                                .inner_margin(egui::Margin::same(8.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height((ui.available_height() - 2.0).max(120.0));
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Command output & plan analysis:")
                                                .color(TEXT_DIM)
                                                .small(),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.small_button("Clear").clicked() {
                                                    self.lines.clear();
                                                }
                                                if ui.small_button("Copy All").clicked() {
                                                    ctx.copy_text(self.lines.join("\n"));
                                                    self.status =
                                                        "Output copied to clipboard".to_string();
                                                    self.status_kind = StatusKind::Ok;
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(6.0);
                                    egui::Frame::none()
                                        .fill(WINDOW)
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .inner_margin(egui::Margin::same(6.0))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.set_min_height(
                                                (ui.available_height() - 2.0).max(100.0),
                                            );
                                            let mut text = self.lines.join("\n");
                                            egui::ScrollArea::vertical()
                                                .id_salt("output-scroll")
                                                .auto_shrink([false, false])
                                                .show(ui, |ui| {
                                                    ui.add(
                                                        egui::TextEdit::multiline(&mut text)
                                                            .font(egui::TextStyle::Monospace)
                                                            .frame(false)
                                                            .desired_width(f32::INFINITY),
                                                    );
                                                });
                                        });
                                });
                        });
                });
        }

        // 4. Main Workspace Panel (Metro Header + 4 Colorful Nav Tiles + Side-by-Side Content)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(WINDOW)
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                // Slim Metro App Banner
                egui::Frame::none()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("HYBRIDKIT").size(16.0).strong().color(ACCENT));
                            ui.label(
                                RichText::new(format!(
                                    "by {}  |",
                                    hybridkit_core::tool_author()
                                ))
                                .color(TEXT_DIM)
                                .small(),
                            );
                            ui.hyperlink_to(
                                RichText::new(hybridkit_core::tool_website_display()).small(),
                                hybridkit_core::tool_website(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| match &self.config {
                                    Ok(set) => {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} presets  |  {} components  |  {} tweaks",
                                                set.presets.len(),
                                                set.checklist_items.len(),
                                                set.tweaks.software.len()
                                                    + set.tweaks.system.len()
                                                    + set.tweaks.default_user.len()
                                            ))
                                            .color(STATUS_OK)
                                            .strong()
                                            .small(),
                                        );
                                    }
                                    Err(_) => {
                                        ui.label(
                                            RichText::new("Config Error")
                                                .color(STATUS_ERR)
                                                .strong()
                                                .small(),
                                        );
                                    }
                                },
                            );
                        });
                    });

                ui.add_space(8.0);

                // 4 Colorful Side-by-Side Metro Navigation Tiles
                ui.columns(4, |cols| {
                    let tiles = [
                        (
                            Tab::Inspect,
                            "1. INSPECT",
                            "Probe & Editions (2 steps)",
                            SECTION_BLUE,
                            SECTION_BLUE_BG,
                        ),
                        (
                            Tab::Wizard,
                            "2. WIZARD",
                            "Easy 7-Page Guided Builder",
                            SECTION_TEAL,
                            SECTION_TEAL_BG,
                        ),
                        (
                            Tab::Build,
                            "3. BUILD",
                            "Stage & Verify (2 steps)",
                            SECTION_GREEN,
                            SECTION_GREEN_BG,
                        ),
                        (
                            Tab::Tools,
                            "4. TOOLS",
                            "Diagnostics & Catalogs (3)",
                            SECTION_PURPLE,
                            SECTION_PURPLE_BG,
                        ),
                    ];
                    for (idx, (tab, title, sub, accent, tint)) in tiles.into_iter().enumerate() {
                        if metro_nav_tile(&mut cols[idx], title, sub, accent, tint, self.tab == tab)
                            .clicked()
                        {
                            self.tab = tab;
                        }
                    }
                });

                ui.add_space(8.0);

                // Tab Body (vertical scroll safety on smaller windows; never horizontal scroll)
                egui::ScrollArea::vertical()
                    .id_salt("main-body-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        Tab::Inspect => self.inspect_ui(ui),
                        Tab::Wizard => self.wizard_ui(ui),
                        Tab::Build => self.build_ui(ui),
                        Tab::Tools => self.tools_ui(ui),
                    });
            });
    }
}

impl HybridKitGui {
    fn inspect_ui(&mut self, ui: &mut egui::Ui) {
        const STEPS: [&str; 2] = ["1. Source Image", "2. Summary & Editions"];
        substage_bar(ui, &STEPS, &mut self.inspect_step, SECTION_BLUE, SECTION_BLUE_BG);

        match self.inspect_step {
            0 => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Step 1.1: Choose Source Image",
                        "ISO, WIM, or ESD",
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            ui.label(RichText::new("Windows image path:").strong().small());
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let room = (ui.available_width() - 96.0).max(140.0);
                                let response = ui.add(
                                    egui::TextEdit::singleline(&mut self.path)
                                        .hint_text("Select Windows 10 or 11 ISO / WIM / ESD")
                                        .desired_width(room),
                                );
                                let enter = response.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if button(ui, "Browse...").clicked() {
                                    self.browse(true);
                                }
                                if enter {
                                    self.inspect();
                                }
                            });
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if primary_button(ui, "Inspect & Continue >").clicked() {
                                    self.inspect();
                                }
                                if button(ui, "Skip to Wizard >").clicked() {
                                    self.tab = Tab::Wizard;
                                    self.wizard_step = 0;
                                }
                            });
                            ui.add_space(8.0);
                            if button(ui, "Load Existing Plan into Wizard...").clicked()
                                && self.browse_plan()
                            {
                                self.load_plan_into_wizard();
                            }
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Supported Images & OS Matching",
                        "Non-destructive inspection",
                        SECTION_TEAL,
                        SECTION_TEAL_BG,
                        |ui| {
                            tint_strip(ui, SECTION_TEAL_BG, SECTION_TEAL, |ui| {
                                ui.label(RichText::new("WIM & ESD Metadata").strong());
                                ui.label(
                                    RichText::new(
                                        "Reads embedded XML edition list, index numbers, architecture, build number, and size, then matches against support-matrix.json.",
                                    )
                                    .color(TEXT_DIM)
                                    .small(),
                                );
                            });
                            ui.add_space(8.0);
                            tint_strip(ui, SECTION_BLUE_BG, SECTION_BLUE, |ui| {
                                ui.label(RichText::new("ISO Images").strong());
                                ui.label(
                                    RichText::new(
                                        "Validates ISO9660 volume headers cleanly and lets you choose Windows 10 or Windows 11 targets inside the guided Wizard.",
                                    )
                                    .color(TEXT_DIM)
                                    .small(),
                                );
                            });
                        },
                    );
                });
            }
            _ => {
                if let Some(info) = self.last_info.clone() {
                    ui.columns(2, |cols| {
                        section_box(
                            &mut cols[0],
                            "Image Summary",
                            info.kind.label(),
                            SECTION_TEAL,
                            SECTION_TEAL_BG,
                            |ui| {
                                tint_strip(ui, SECTION_TEAL_BG, SECTION_TEAL, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  —  {}  ({} edition(s))",
                                            info.kind.label(),
                                            image::format_size(info.size_bytes),
                                            info.editions.len()
                                        ))
                                        .strong(),
                                    );
                                });
                                ui.add_space(8.0);
                                egui::Grid::new("inspect-meta")
                                    .num_columns(2)
                                    .spacing([12.0, 6.0])
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("Container:").color(TEXT_DIM));
                                        ui.label(info.kind.label());
                                        ui.end_row();
                                        ui.label(RichText::new("File size:").color(TEXT_DIM));
                                        ui.label(image::format_size(info.size_bytes));
                                        ui.end_row();
                                        if let Some(label) = &info.volume_label {
                                            ui.label(RichText::new("Volume label:").color(TEXT_DIM));
                                            ui.label(label);
                                            ui.end_row();
                                        }
                                        if let Some(count) = info.wim_image_count {
                                            ui.label(
                                                RichText::new("Header images:").color(TEXT_DIM),
                                            );
                                            ui.label(count.to_string());
                                            ui.end_row();
                                        }
                                    });
                                ui.add_space(10.0);
                                if info.editions.is_empty()
                                    && primary_button(ui, "Start Guided Wizard >").clicked()
                                {
                                    self.tab = Tab::Wizard;
                                    self.wizard_step = 0;
                                }
                            },
                        );

                        section_box(
                            &mut cols[1],
                            "Detected Editions",
                            &format!("{} found", info.editions.len()),
                            SECTION_PURPLE,
                            SECTION_PURPLE_BG,
                            |ui| {
                                if info.editions.is_empty() {
                                    ui.label(
                                        RichText::new(
                                            "No embedded WIM/ESD XML editions (standard ISO container). Click 'Start Guided Wizard' to choose Target Windows 10/11 and Preset.",
                                        )
                                        .color(TEXT_DIM),
                                    );
                                } else {
                                    egui::ScrollArea::vertical()
                                        .id_salt("inspect-editions-scroll")
                                        .max_height(390.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            for ed in &info.editions {
                                                let os_str = ed
                                                    .os_family()
                                                    .map(target_os_label)
                                                    .unwrap_or("Unknown OS");
                                                let matrix = match (&self.config, ed.build_number())
                                                {
                                                    (Ok(cfg), Some(build)) => cfg
                                                        .match_version(build, &ed.name)
                                                        .map(|m| {
                                                            format!(
                                                                "{} | Tier {} | EOL {}",
                                                                m.id, m.tier, m.eol
                                                            )
                                                        })
                                                        .unwrap_or_else(|| {
                                                            "Unmatched build".to_string()
                                                        }),
                                                    _ => "Not matched".to_string(),
                                                };
                                                let size = ed
                                                    .total_bytes
                                                    .map(image::format_size)
                                                    .unwrap_or_else(|| "-".to_string());

                                                tint_strip(
                                                    ui,
                                                    SECTION_PURPLE_BG,
                                                    SECTION_PURPLE,
                                                    |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "#{} — {}",
                                                                    ed.index, ed.name
                                                                ))
                                                                .strong(),
                                                            );
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    if primary_button(
                                                                        ui,
                                                                        "Select & Next >",
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        self.use_edition_in_wizard(
                                                                            ed.index,
                                                                        );
                                                                    }
                                                                },
                                                            );
                                                        });
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{os_str}  |  Arch: {}  |  Build: {}  |  Size: {size}",
                                                                ed.arch.as_deref().unwrap_or("-"),
                                                                ed.version.as_deref().unwrap_or("-"),
                                                            ))
                                                            .color(TEXT_DIM)
                                                            .small(),
                                                        );
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Support Matrix: {matrix}"
                                                            ))
                                                            .small(),
                                                        );
                                                    },
                                                );
                                                ui.add_space(6.0);
                                            }
                                        });
                                }
                            },
                        );
                    });
                } else {
                    section_box(
                        ui,
                        "No Image Inspected Yet",
                        "Inspect a file on Page 1 first",
                        SECTION_AMBER,
                        SECTION_AMBER_BG,
                        |ui| {
                            ui.label("Go back to Page 1 to choose and inspect an ISO, WIM, or ESD file, or jump directly to the Guided Wizard.");
                            ui.add_space(8.0);
                            if primary_button(ui, "< Choose Image").clicked() {
                                self.inspect_step = 0;
                            }
                        },
                    );
                }
            }
        }

        step_footer(ui, &STEPS, &mut self.inspect_step, SECTION_BLUE);
    }

    fn wizard_ui(&mut self, ui: &mut egui::Ui) {
        const STEPS: [&str; 7] = [
            "1. Target & OS",
            "2. Preset",
            "3. Keep Tags",
            "4. Debloat & Boot",
            "5. Deep & Tweaks",
            "6. Rust & Boot",
            "7. Review & Save",
        ];
        substage_bar(ui, &STEPS, &mut self.wizard_step, SECTION_TEAL, SECTION_TEAL_BG);

        struct PresetRow {
            id: String,
            name: String,
            description: String,
            profile: String,
            safety: String,
            deep_tier: String,
            require_vm: bool,
            acknowledge: Option<String>,
        }

        let (presets, tags, extras, debloat_counts, config_error) = match &self.config {
            Ok(set) => {
                let p = set
                    .presets
                    .iter()
                    .map(|preset| PresetRow {
                        id: preset.id.clone(),
                        name: preset.name.clone(),
                        description: preset.description.clone(),
                        profile: preset.profile.clone(),
                        safety: preset.safety.clone(),
                        deep_tier: preset.deep_tier.clone(),
                        require_vm: preset.require_vm,
                        acknowledge: preset.acknowledge.clone(),
                    })
                    .collect();
                let t: Vec<(String, String, String)> = set
                    .keep_tags
                    .iter()
                    .map(|tag| (tag.id.clone(), tag.name.clone(), tag.settings.clone()))
                    .collect();
                let e: Vec<(String, String, u64)> = set
                    .boot_extras
                    .iter()
                    .map(|ex| (ex.id.clone(), ex.name.clone(), ex.size_mb))
                    .collect();
                let lists = set.debloat.lists();
                let d: Vec<(&'static str, usize)> = wizard::DEBLOAT_GROUPS
                    .iter()
                    .map(|(group, list_name)| {
                        let count = lists
                            .iter()
                            .find(|(name, _)| name == list_name)
                            .map(|(_, items)| items.len())
                            .unwrap_or(0);
                        (*group, count)
                    })
                    .collect();
                (p, t, e, d, None)
            }
            Err(err) => (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Some(err.clone()),
            ),
        };

        if let Some(error) = &config_error {
            section_box(
                ui,
                "Configuration Error",
                "Cannot load config tree",
                SECTION_AMBER,
                SECTION_AMBER_BG,
                |ui| {
                    ui.label(RichText::new(error).color(STATUS_ERR));
                },
            );
            return;
        }

        let needle = self.custom_filter.trim().to_ascii_lowercase();
        let matches_filter = |a: &str, b: &str| -> bool {
            needle.is_empty()
                || a.to_ascii_lowercase().contains(&needle)
                || b.to_ascii_lowercase().contains(&needle)
        };

        match self.wizard_step {
            // PAGE 1: Target Image & Windows 10/11
            0 => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Source Image & Format",
                        "Choose ISO, WIM, or ESD",
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            ui.label(RichText::new("Windows image path:").strong().small());
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let room = (ui.available_width() - 96.0).max(120.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.path)
                                        .hint_text("Path to Windows 10 or 11 ISO / WIM / ESD")
                                        .desired_width(room),
                                );
                                if button(ui, "Browse...").clicked() {
                                    self.browse(false);
                                }
                            });

                            ui.add_space(10.0);
                            ui.label(RichText::new("Container Type:").strong().small());
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                for kind in wizard::TARGET_KINDS {
                                    if seg_button(
                                        ui,
                                        &kind.to_ascii_uppercase(),
                                        self.kind == kind,
                                        SECTION_BLUE,
                                    )
                                    .clicked()
                                    {
                                        self.kind = kind.to_string();
                                    }
                                }
                            });

                            if self.kind != "iso" {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("WIM / ESD Edition Index:").strong());
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.index)
                                            .hint_text("1")
                                            .desired_width(56.0),
                                    );
                                });
                            }

                            ui.add_space(14.0);
                            if button(ui, "Load Existing Plan into Wizard...").clicked()
                                && self.browse_plan()
                            {
                                self.load_plan_into_wizard();
                            }
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Target Windows Edition Family",
                        "Tailor removals & tweaks for Win 10 or Win 11",
                        SECTION_TEAL,
                        SECTION_TEAL_BG,
                        |ui| {
                            let prev_os = self.target_os.clone();
                            let os_cards = [
                                (
                                    "auto",
                                    "Auto (Windows 10 & Windows 11)",
                                    "Includes shared servicing components and registry policies compatible with both Windows 10 and Windows 11.",
                                ),
                                (
                                    "win10",
                                    "Windows 10 (1903 – 22H2 / LTSC)",
                                    "Enables Windows 10 Feeds/News taskbar tweaks and omits Windows 11-only Copilot, Teams, and Clipchamp items.",
                                ),
                                (
                                    "win11",
                                    "Windows 11 (22H2 – 26H2 / LTSC)",
                                    "Enables Copilot/Widgets/Chat policies and Copilot/Clipchamp/Teams AppX removal while skipping Windows 10-only keys.",
                                ),
                            ];
                            for (os_id, title, desc) in os_cards {
                                if metro_choice_card(
                                    ui,
                                    title,
                                    desc,
                                    self.target_os == os_id,
                                    SECTION_TEAL,
                                    SECTION_TEAL_BG,
                                )
                                .clicked()
                                {
                                    self.target_os = os_id.to_string();
                                }
                                ui.add_space(6.0);
                            }
                            if self.target_os != prev_os {
                                self.sync_custom_from_preset(self.custom_mode);
                            }
                        },
                    );
                });
            }

            // PAGE 2: Preset & Posture
            1 => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Choose Preset Profile",
                        &format!("{} presets", presets.len()),
                        SECTION_TEAL,
                        SECTION_TEAL_BG,
                        |ui| {
                            let prev_preset = self.preset.clone();
                            egui::Frame::none()
                                .fill(WINDOW)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .inner_margin(egui::Margin::same(4.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    egui::ScrollArea::vertical()
                                        .id_salt("wizard-presets-scroll")
                                        .max_height(380.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            for row in &presets {
                                                let selected = self.preset == row.id;
                                                let (badge, badge_col) = safety_badge(&row.safety);
                                                let row_bg = if selected {
                                                    SECTION_TEAL
                                                } else {
                                                    SURFACE
                                                };
                                                let resp = egui::Frame::none()
                                                    .fill(row_bg)
                                                    .stroke(Stroke::new(
                                                        1.0_f32,
                                                        if selected {
                                                            SECTION_TEAL
                                                        } else {
                                                            WINDOW
                                                        },
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(
                                                        8.0, 4.0,
                                                    ))
                                                    .show(ui, |ui| {
                                                        ui.set_width(ui.available_width());
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(format!("{badge:<9}"))
                                                                    .color(if selected {
                                                                        SURFACE
                                                                    } else {
                                                                        badge_col
                                                                    })
                                                                    .strong()
                                                                    .small(),
                                                            );
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{:<12}",
                                                                    row.id
                                                                ))
                                                                .color(if selected {
                                                                    SURFACE
                                                                } else {
                                                                    TEXT
                                                                })
                                                                .strong()
                                                                .small(),
                                                            );
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "[{:<7} {}] {}",
                                                                    row.profile,
                                                                    row.deep_tier,
                                                                    row.name
                                                                ))
                                                                .color(if selected {
                                                                    Color32::from_rgb(
                                                                        0xEB, 0xF2, 0xFA,
                                                                    )
                                                                } else {
                                                                    TEXT_DIM
                                                                })
                                                                .small(),
                                                            );
                                                        });
                                                    })
                                                    .response
                                                    .interact(egui::Sense::click())
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                                if resp.clicked() {
                                                    self.preset = row.id.clone();
                                                }
                                            }
                                        });
                                });
                            if self.preset != prev_preset {
                                if self.preset == "custom" {
                                    self.custom_mode = true;
                                }
                                self.sync_custom_from_preset(false);
                            }
                        },
                    );

                    let selected_subtitle = self.preset.clone();
                    section_box(
                        &mut cols[1],
                        "Selected Preset & Base Posture",
                        &selected_subtitle,
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            if let Some(selected) = presets.iter().find(|p| p.id == self.preset) {
                                let (badge, color) = safety_badge(&selected.safety);
                                tint_strip(ui, SECTION_BLUE_BG, SECTION_BLUE, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(badge).color(color).strong());
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  —  {} ({})",
                                                selected.id, selected.profile, selected.deep_tier
                                            ))
                                            .strong(),
                                        );
                                    });
                                    ui.add_space(4.0);
                                    if !selected.description.is_empty() {
                                        ui.label(RichText::new(&selected.description));
                                    }
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Defaults loaded: {} deep items, {} tweaks, {} Rust tools ({})",
                                            self.custom_deep.len(),
                                            self.custom_tweaks.len(),
                                            self.custom_tools.len(),
                                            target_os_label(&self.target_os)
                                        ))
                                        .color(TEXT_DIM)
                                        .small(),
                                    );
                                });

                                if let Some(ack) = &selected.acknowledge {
                                    ui.add_space(8.0);
                                    info_bar(ui, ack, STATUS_WARN);
                                } else if selected.require_vm {
                                    ui.add_space(8.0);
                                    info_bar(
                                        ui,
                                        "VM or snapshot testing recommended before installing this profile on bare metal.",
                                        STATUS_WARN,
                                    );
                                }
                            }

                            ui.add_space(12.0);
                            ui.label(RichText::new("Base Posture Override:").strong().small());
                            let prev_profile = self.profile_override.clone();
                            ui.horizontal(|ui| {
                                for p in [FROM_PRESET, "lean", "extreme"] {
                                    if seg_button(
                                        ui,
                                        p,
                                        self.profile_override == p,
                                        SECTION_BLUE,
                                    )
                                    .clicked()
                                    {
                                        self.profile_override = p.to_string();
                                    }
                                }
                            });
                            if self.profile_override != prev_profile {
                                self.sync_custom_from_preset(true);
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "'lean' isolates safe baseline policies (never loads extreme.json); 'extreme' applies power-user tweaks.",
                                )
                                .color(TEXT_DIM)
                                .small(),
                            );
                        },
                    );
                });
            }

            // PAGE 3: Keep Protections (2-Col Clear Checklist with Settings Descriptions)
            2 => {
                section_box(
                    ui,
                    "Protect Essential Windows Features (Keep Tags)",
                    &format!("{} available tags", tags.len()),
                    SECTION_AMBER,
                    SECTION_AMBER_BG,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(
                                    "Any checked tag automatically shields matching components from removal in later steps.",
                                )
                                .color(TEXT_DIM)
                                .small(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Clear Extra Tags").clicked() {
                                        self.keep.clear();
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);
                        egui::Frame::none()
                            .fill(WINDOW)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical()
                                    .id_salt("wizard-keep-scroll")
                                    .max_height(330.0)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.columns(2, |pair| {
                                            for (idx, (id, name, tip)) in tags.iter().enumerate() {
                                                let col = &mut pair[idx % 2];
                                                let mut checked =
                                                    has_csv_token(&self.keep, id, false);
                                                col.style_mut().wrap_mode =
                                                    Some(egui::TextWrapMode::Wrap);
                                                if col
                                                    .checkbox(
                                                        &mut checked,
                                                        RichText::new(format!("{name} ({id})"))
                                                            .strong()
                                                            .small(),
                                                    )
                                                    .changed()
                                                {
                                                    toggle_csv_token(&mut self.keep, id, false);
                                                }
                                                if !tip.is_empty() {
                                                    col.label(
                                                        RichText::new(format!("    {tip}"))
                                                            .color(TEXT_DIM)
                                                            .small(),
                                                    );
                                                }
                                                col.add_space(4.0);
                                            }
                                        });
                                    });
                            });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Active Keep CSV:").small());
                            ui.add(
                                egui::TextEdit::singleline(&mut self.keep)
                                    .hint_text("e.g. store, fonts, hibernation")
                                    .desired_width(ui.available_width()),
                            );
                        });
                    },
                );
            }

            // PAGE 4: Debloat & Boot Extras
            3 => {
                let Ok(config) = self.config.clone() else {
                    return;
                };
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Quick Debloat Groups & Boot Media",
                        "Bulk toggles & cleanup",
                        SECTION_AMBER,
                        SECTION_AMBER_BG,
                        |ui| {
                            ui.label(RichText::new("Quick Debloat Groups:").strong().small());
                            ui.add_space(4.0);
                            for (group_name, count) in &debloat_counts {
                                let mut checked = has_csv_token(&self.debloat, group_name, false);
                                if ui
                                    .checkbox(
                                        &mut checked,
                                        format!("Remove {group_name} ({count} items)"),
                                    )
                                    .changed()
                                {
                                    toggle_csv_token(&mut self.debloat, group_name, false);
                                }
                            }

                            ui.add_space(10.0);
                            ui.label(RichText::new("DISM Image Cleanup:").strong().small());
                            ui.checkbox(
                                &mut self.reset_base,
                                "Enable -ResetBase cleanup (T0–T3 plans only)",
                            );

                            ui.add_space(10.0);
                            ui.label(RichText::new("Optional Boot Media Extras:").strong().small());
                            ui.add_space(4.0);
                            for (id, name, size_mb) in &extras {
                                let mut checked = has_csv_token(&self.extras, id, false);
                                if ui
                                    .checkbox(&mut checked, format!("{id} ({size_mb} MB) — {name}"))
                                    .changed()
                                {
                                    toggle_csv_token(&mut self.extras, id, false);
                                }
                            }

                            ui.add_space(8.0);
                            ui.label(RichText::new("Selected Debloat CSV:").small());
                            ui.add(
                                egui::TextEdit::singleline(&mut self.debloat)
                                    .hint_text("apps, features, tasks, services, or item ids")
                                    .desired_width(ui.available_width()),
                            );
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Individual Debloat Items",
                        "Search & pick specific items",
                        SECTION_PURPLE,
                        SECTION_PURPLE_BG,
                        |ui| {
                            let mut select_all = false;
                            let mut clear_all = false;
                            ui.horizontal(|ui| {
                                ui.label("Search:");
                                let room = (ui.available_width() - 180.0).max(90.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.custom_filter)
                                        .hint_text("filter item name...")
                                        .desired_width(room),
                                );
                                if !self.custom_filter.is_empty() && ui.small_button("x").clicked()
                                {
                                    self.custom_filter.clear();
                                }
                                if ui.small_button("Select All").clicked() {
                                    select_all = true;
                                }
                                if ui.small_button("Clear All").clicked() {
                                    clear_all = true;
                                }
                            });
                            let groups = [
                                ("Provisioned Apps", &config.debloat.provisioned_apps),
                                ("Optional Features", &config.debloat.optional_features),
                                ("Scheduled Tasks", &config.debloat.scheduled_tasks),
                                ("Services", &config.debloat.services),
                            ];
                            if select_all || clear_all {
                                for (group_label, list) in &groups {
                                    for item in *list {
                                        if !matches_filter(item, group_label) {
                                            continue;
                                        }
                                        let present = has_csv_token(&self.debloat, item, true);
                                        if (select_all && !present) || (clear_all && present) {
                                            toggle_csv_token(&mut self.debloat, item, true);
                                        }
                                    }
                                }
                            }
                            ui.add_space(6.0);
                            egui::Frame::none()
                                .fill(WINDOW)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .inner_margin(egui::Margin::same(6.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    egui::ScrollArea::vertical()
                                        .id_salt("wizard-debloat-items-scroll")
                                        .max_height(330.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            for (group_label, list) in &groups {
                                                ui.label(
                                                    RichText::new(*group_label).strong().small(),
                                                );
                                                for item in *list {
                                                    if !matches_filter(item, group_label) {
                                                        continue;
                                                    }
                                                    let mut checked =
                                                        has_csv_token(&self.debloat, item, true);
                                                    if ui
                                                        .checkbox(
                                                            &mut checked,
                                                            RichText::new(item).small(),
                                                        )
                                                        .changed()
                                                    {
                                                        toggle_csv_token(
                                                            &mut self.debloat,
                                                            item,
                                                            true,
                                                        );
                                                    }
                                                }
                                                ui.add_space(6.0);
                                            }
                                        });
                                });
                        },
                    );
                });
            }

            // PAGE 5: Deep Components & Registry Tweaks
            4 => {
                let Ok(config) = self.config.clone() else {
                    return;
                };
                let editable = self.custom_mode || self.preset == "custom";
                section_box(
                    ui,
                    "Deep Components & Registry Tweaks",
                    if editable {
                        "Customizing individual items"
                    } else {
                        "Preset preview (check 'Customize' to edit)"
                    },
                    SECTION_PURPLE,
                    SECTION_PURPLE_BG,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.checkbox(
                                &mut self.custom_mode,
                                RichText::new("Customize individual components & tweaks").strong(),
                            );
                            ui.add_space(10.0);
                            ui.label("Max Tier:");
                            let prev_tier = self.custom_tier.clone();
                            egui::ComboBox::from_id_salt("wizard-tier")
                                .width(64.0)
                                .selected_text(self.custom_tier.clone())
                                .show_ui(ui, |ui| {
                                    for tier in ["T0", "T1", "T2", "T3", "T4"] {
                                        ui.selectable_value(
                                            &mut self.custom_tier,
                                            tier.to_string(),
                                            tier,
                                        );
                                    }
                                });
                            if self.custom_tier != prev_tier {
                                self.custom_mode = true;
                                self.sync_custom_from_preset(true);
                            }
                            if ui.small_button("Reset Defaults").clicked() {
                                self.sync_custom_from_preset(false);
                            }
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if seg_button(
                                ui,
                                &format!("Deep Components ({})", self.custom_deep.len()),
                                self.deep_tweaks_tab == DeepTweaksTab::Components,
                                SECTION_PURPLE,
                            )
                            .clicked()
                            {
                                self.deep_tweaks_tab = DeepTweaksTab::Components;
                            }
                            if seg_button(
                                ui,
                                &format!("Registry Tweaks ({})", self.custom_tweaks.len()),
                                self.deep_tweaks_tab == DeepTweaksTab::Tweaks,
                                SECTION_PURPLE,
                            )
                            .clicked()
                            {
                                self.deep_tweaks_tab = DeepTweaksTab::Tweaks;
                            }

                            ui.add_space(12.0);
                            ui.label("Search:");
                            let room = (ui.available_width() - 220.0).max(100.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.custom_filter)
                                    .hint_text("filter by id, key, or name...")
                                    .desired_width(room),
                            );
                            if !self.custom_filter.is_empty() && ui.small_button("x").clicked() {
                                self.custom_filter.clear();
                            }
                        });

                        let effective_profile = if self.profile_override == FROM_PRESET {
                            config
                                .find_preset(&self.preset)
                                .map(|p| p.profile.as_str())
                                .unwrap_or("lean")
                        } else {
                            self.profile_override.as_str()
                        };

                        if editable {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let select_all = ui.small_button("Select All Visible").clicked();
                                let clear_all = ui.small_button("Clear All Visible").clicked();
                                if select_all || clear_all {
                                    match self.deep_tweaks_tab {
                                        DeepTweaksTab::Components => {
                                            for item in &config.checklist_items {
                                                if item.blocked
                                                    || !item.supports_os(&self.target_os)
                                                    || !matches_filter(&item.id, &item.name)
                                                {
                                                    continue;
                                                }
                                                if select_all && !self.custom_deep.contains(&item.id)
                                                {
                                                    self.custom_deep.push(item.id.clone());
                                                } else if clear_all {
                                                    self.custom_deep.retain(|id| id != &item.id);
                                                }
                                            }
                                        }
                                        DeepTweaksTab::Tweaks => {
                                            for (hive, _, changes) in
                                                config.hive_iter(effective_profile == "extreme")
                                            {
                                                for change in changes {
                                                    if !change.supports_os(&self.target_os) {
                                                        continue;
                                                    }
                                                    let id = plan::tweak_id(
                                                        hive,
                                                        &change.key,
                                                        &change.name,
                                                    );
                                                    if !matches_filter(&id, &change.key) {
                                                        continue;
                                                    }
                                                    if select_all
                                                        && !self.custom_tweaks.contains(&id)
                                                    {
                                                        self.custom_tweaks.push(id);
                                                    } else if clear_all {
                                                        self.custom_tweaks.retain(|t| {
                                                            t != &id && t != &change.name
                                                        });
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            });
                        }

                        ui.add_space(6.0);
                        egui::Frame::none()
                            .fill(WINDOW)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical()
                                    .id_salt("wizard-page5-scroll")
                                    .max_height(310.0)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                        match self.deep_tweaks_tab {
                                            DeepTweaksTab::Components => {
                                                for item in &config.checklist_items {
                                                    if !matches_filter(&item.id, &item.name) {
                                                        continue;
                                                    }
                                                    let os_ok = item.supports_os(&self.target_os);
                                                    let mut checked =
                                                        self.custom_deep.contains(&item.id);
                                                    let os_tag = if item.os.is_empty() {
                                                        "win10/11".to_string()
                                                    } else {
                                                        item.os.join("/")
                                                    };
                                                    let label = format!(
                                                        "[{} | {}] {} ({} MB) — {}",
                                                        item.tier,
                                                        os_tag,
                                                        item.name,
                                                        item.size_mb,
                                                        item.id
                                                    );
                                                    let resp = ui.add_enabled(
                                                        editable && !item.blocked && os_ok,
                                                        egui::Checkbox::new(
                                                            &mut checked,
                                                            RichText::new(label).small(),
                                                        ),
                                                    );
                                                    if resp.changed() {
                                                        toggle_vec_item(
                                                            &mut self.custom_deep,
                                                            &item.id,
                                                        );
                                                    }
                                                    let tip = if item.blocked {
                                                        format!(
                                                            "BLOCKED (T5): breaks {}",
                                                            item.breaks.join(", ")
                                                        )
                                                    } else if !os_ok {
                                                        format!(
                                                            "Not applicable to {} (targets {:?})",
                                                            target_os_label(&self.target_os),
                                                            item.os
                                                        )
                                                    } else if !item.breaks.is_empty() {
                                                        format!(
                                                            "Target: {} | May break: {} | Restore: {}",
                                                            item.target,
                                                            item.breaks.join(", "),
                                                            item.restore
                                                        )
                                                    } else {
                                                        format!("Target: {}", item.target)
                                                    };
                                                    resp.on_hover_text(tip);
                                                }
                                            }
                                            DeepTweaksTab::Tweaks => {
                                                for (hive, _, changes) in
                                                    config.hive_iter(effective_profile == "extreme")
                                                {
                                                    for change in changes {
                                                        if !change.supports_os(&self.target_os) {
                                                            continue;
                                                        }
                                                        let id = plan::tweak_id(
                                                            hive,
                                                            &change.key,
                                                            &change.name,
                                                        );
                                                        if !matches_filter(&id, &change.key) {
                                                            continue;
                                                        }
                                                        let mut checked =
                                                            self.custom_tweaks.contains(&id)
                                                                || self
                                                                    .custom_tweaks
                                                                    .contains(&change.name);
                                                        let os_tag = if change.os.is_empty() {
                                                            String::new()
                                                        } else {
                                                            format!(" [{}]", change.os.join("/"))
                                                        };
                                                        let label = format!(
                                                            "[{hive}{os_tag}] {}\\{} = {}",
                                                            change.key, change.name, change.value
                                                        );
                                                        if ui
                                                            .add_enabled(
                                                                editable,
                                                                egui::Checkbox::new(
                                                                    &mut checked,
                                                                    RichText::new(label).small(),
                                                                ),
                                                            )
                                                            .changed()
                                                        {
                                                            toggle_vec_item(
                                                                &mut self.custom_tweaks,
                                                                &id,
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    });
                            });
                    },
                );
            }

            // PAGE 6: Companion Rust Tools & Multiboot
            5 => {
                let Ok(config) = self.config.clone() else {
                    return;
                };
                let editable = self.custom_mode || self.preset == "custom";
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Companion Rust Tools",
                        &format!("{} selected", self.custom_tools.len()),
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            let prev_rust = self.rust_choice.clone();
                            ui.horizontal(|ui| {
                                ui.label("Profile:");
                                egui::ComboBox::from_id_salt("wizard-rust")
                                    .width(96.0)
                                    .selected_text(self.rust_choice.clone())
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.rust_choice,
                                            FROM_PRESET.to_string(),
                                            FROM_PRESET,
                                        );
                                        for profile in wizard::RUST_PROFILES {
                                            ui.selectable_value(
                                                &mut self.rust_choice,
                                                profile.to_string(),
                                                profile,
                                            );
                                        }
                                    });
                                ui.checkbox(&mut self.custom_mode, "Customize");
                            });
                            if self.rust_choice != prev_rust {
                                let chosen = self.rust_choice.clone();
                                self.set_rust_choice(&chosen);
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label("Search:");
                                let room = (ui.available_width() - 165.0).max(80.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.custom_filter)
                                        .hint_text("filter tool...")
                                        .desired_width(room),
                                );
                                if editable {
                                    if ui.small_button("All").clicked() {
                                        for tool in &config.rust_tools {
                                            if matches_filter(&tool.id, &tool.name)
                                                && !self.custom_tools.contains(&tool.id)
                                            {
                                                self.custom_tools.push(tool.id.clone());
                                            }
                                        }
                                    }
                                    if ui.small_button("None").clicked() {
                                        for tool in &config.rust_tools {
                                            if matches_filter(&tool.id, &tool.name) {
                                                self.custom_tools.retain(|id| id != &tool.id);
                                            }
                                        }
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            egui::Frame::none()
                                .fill(WINDOW)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .inner_margin(egui::Margin::same(6.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    egui::ScrollArea::vertical()
                                        .id_salt("wizard-rust-scroll")
                                        .max_height(300.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            for tool in &config.rust_tools {
                                                if !matches_filter(&tool.id, &tool.name) {
                                                    continue;
                                                }
                                                let mut checked =
                                                    self.custom_tools.contains(&tool.id);
                                                let label = format!(
                                                    "{} [{} | {} | {}] — {}",
                                                    tool.id,
                                                    tool.category,
                                                    tool.install,
                                                    tool.risk,
                                                    tool.name
                                                );
                                                let resp = ui.add_enabled(
                                                    editable,
                                                    egui::Checkbox::new(
                                                        &mut checked,
                                                        RichText::new(label).small(),
                                                    ),
                                                );
                                                if resp.changed() {
                                                    toggle_vec_item(
                                                        &mut self.custom_tools,
                                                        &tool.id,
                                                    );
                                                }
                                                let tip = match (tool.replaces.is_empty(), tool.why.is_empty()) {
                                                    (false, false) => format!(
                                                        "Installer: {} | Replaces: {} — {}",
                                                        tool.install, tool.replaces, tool.why
                                                    ),
                                                    (false, true) => format!(
                                                        "Installer: {} | Replaces: {}",
                                                        tool.install, tool.replaces
                                                    ),
                                                    (true, false) => format!(
                                                        "Installer: {} — {}",
                                                        tool.install, tool.why
                                                    ),
                                                    (true, true) => format!("Installer: {}", tool.install),
                                                };
                                                resp.on_hover_text(tip);
                                            }
                                        });
                                });
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Multiboot Setup",
                        "Optional multi-ISO layout",
                        SECTION_TEAL,
                        SECTION_TEAL_BG,
                        |ui| {
                            ui.checkbox(
                                &mut self.custom_multiboot_enabled,
                                RichText::new("Include multiboot section in plan").strong(),
                            );
                            if self.custom_multiboot_enabled {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label("Multiboot Mode:");
                                    for mode in ["separate", "combined"] {
                                        if seg_button(
                                            ui,
                                            mode,
                                            self.custom_multiboot_mode == mode,
                                            SECTION_TEAL,
                                        )
                                        .clicked()
                                        {
                                            self.custom_multiboot_mode = mode.to_string();
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                                ui.label(RichText::new("Windows Sources from Matrix:").strong().small());
                                egui::Frame::none()
                                    .fill(WINDOW)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .inner_margin(egui::Margin::same(6.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical()
                                            .id_salt("wizard-mb-scroll")
                                            .max_height(265.0)
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                for ver in &config.versions {
                                                    let mut checked = self
                                                        .custom_multiboot_sources
                                                        .contains(&ver.id);
                                                    if ui
                                                        .checkbox(
                                                            &mut checked,
                                                            RichText::new(format!(
                                                                "{} ({})",
                                                                ver.name, ver.id
                                                            ))
                                                            .small(),
                                                        )
                                                        .changed()
                                                    {
                                                        toggle_vec_item(
                                                            &mut self.custom_multiboot_sources,
                                                            &ver.id,
                                                        );
                                                    }
                                                }
                                            });
                                    });
                            } else {
                                ui.add_space(8.0);
                                tint_strip(ui, SECTION_TEAL_BG, SECTION_TEAL, |ui| {
                                    ui.label(
                                        RichText::new(
                                            "Leave unchecked for a single-OS Windows 10 or Windows 11 plan.",
                                        )
                                        .color(TEXT_DIM)
                                        .small(),
                                    );
                                });
                            }
                        },
                    );
                });
            }

            // PAGE 7: Review & Save Plan
            _ => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Plan Configuration Summary",
                        "Review every selection",
                        SECTION_GREEN,
                        SECTION_GREEN_BG,
                        |ui| {
                            let use_custom = self.custom_mode || self.preset == "custom";
                            egui::Grid::new("wizard-review-grid")
                                .num_columns(2)
                                .spacing([12.0, 6.0])
                                .show(ui, |ui| {
                                    let rows = [
                                        ("Image:", self.path.trim().to_string()),
                                        (
                                            "Type / Index:",
                                            if self.kind == "iso" {
                                                "iso".to_string()
                                            } else {
                                                format!("{} (index {})", self.kind, if self.index.trim().is_empty() { "1" } else { self.index.trim() })
                                            },
                                        ),
                                        ("Target OS:", target_os_label(&self.target_os).to_string()),
                                        ("Preset:", self.preset.clone()),
                                        ("Posture Override:", self.profile_override.clone()),
                                        ("Keep Tags:", if self.keep.trim().is_empty() { "(preset defaults)".to_string() } else { self.keep.trim().to_string() }),
                                        ("Debloat:", if self.debloat.trim().is_empty() { "(none)".to_string() } else { self.debloat.trim().to_string() }),
                                        ("Deep Components:", format!("{} item(s) ({})", self.custom_deep.len(), if use_custom { format!("custom {}", self.custom_tier) } else { "preset".to_string() })),
                                        ("Registry Tweaks:", format!("{} tweak(s)", self.custom_tweaks.len())),
                                        ("Rust Tools:", format!("{} ({} tools)", self.rust_choice, self.custom_tools.len())),
                                        ("-ResetBase:", if self.reset_base { "Enabled".to_string() } else { "Disabled".to_string() }),
                                        ("Multiboot:", if self.custom_multiboot_enabled { format!("{} ({} sources)", self.custom_multiboot_mode, self.custom_multiboot_sources.len()) } else { "Disabled".to_string() }),
                                    ];
                                    for (k, v) in rows {
                                        ui.label(RichText::new(k).color(TEXT_DIM).small());
                                        ui.label(RichText::new(v).strong().small());
                                        ui.end_row();
                                    }
                                });
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Save Plan & Proceed",
                        "Write plan.json or build",
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            ui.label(RichText::new("Output Plan JSON Path:").strong().small());
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let room = (ui.available_width() - 96.0).max(120.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.plan_path)
                                        .desired_width(room),
                                );
                                if button(ui, "Browse...").clicked() {
                                    self.browse_plan_save();
                                }
                            });
                            ui.add_space(10.0);
                            tint_strip(ui, SECTION_BLUE_BG, SECTION_BLUE, |ui| {
                                ui.label(
                                    RichText::new(
                                        "Click 'Preview Analysis' to estimate MB savings and check rule safety in Live Output before saving.",
                                    )
                                    .color(TEXT_DIM)
                                    .small(),
                                );
                            });
                            ui.add_space(12.0);
                            ui.columns(2, |pair| {
                                if button(&mut pair[0], "Preview Analysis").clicked() {
                                    self.preview_wizard_plan();
                                }
                                pair[0].add_space(4.0);
                                if button(&mut pair[0], "Save Plan Only").clicked() {
                                    self.make_plan();
                                }

                                if button(&mut pair[1], "Make & Build Now").clicked() {
                                    self.make_and_build();
                                }
                                pair[1].add_space(4.0);
                                if primary_button(&mut pair[1], "Save & Go to Build >").clicked()
                                    && self.make_plan()
                                {
                                    self.tab = Tab::Build;
                                    self.build_step = 1;
                                }
                            });
                        },
                    );
                });
            }
        }

        step_footer(ui, &STEPS, &mut self.wizard_step, SECTION_TEAL);
    }

    fn build_ui(&mut self, ui: &mut egui::Ui) {
        const STEPS: [&str; 2] = ["1. Plan & Paths", "2. Stage & Verify"];
        substage_bar(ui, &STEPS, &mut self.build_step, SECTION_GREEN, SECTION_GREEN_BG);

        match self.build_step {
            0 => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Step 3.1: Plan & Output Folder",
                        "Choose plan.json and destination",
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            ui.label(RichText::new("Plan JSON file:").strong().small());
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let room = (ui.available_width() - 96.0).max(120.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.plan_path)
                                        .desired_width(room),
                                );
                                if button(ui, "Browse...").clicked() {
                                    self.browse_plan();
                                }
                            });

                            ui.add_space(10.0);
                            ui.label(RichText::new("Build output folder:").strong().small());
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let room = (ui.available_width() - 96.0).max(120.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.build_dir)
                                        .hint_text("blank: <plan>.build")
                                        .desired_width(room),
                                );
                                if button(ui, "Browse...").clicked() {
                                    self.browse_build_dir();
                                }
                            });
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Validate Before Building",
                        "Rule & ID checks",
                        SECTION_GREEN,
                        SECTION_GREEN_BG,
                        |ui| {
                            tint_strip(ui, SECTION_GREEN_BG, SECTION_GREEN, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Target output folder:\n{}",
                                        self.resolved_build_dir().display()
                                    ))
                                    .small(),
                                );
                            });
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if primary_button(ui, "Validate Plan").clicked() {
                                    self.validate_plan();
                                }
                                if button(ui, "Edit in Wizard").clicked() {
                                    self.load_plan_into_wizard();
                                }
                            });
                        },
                    );
                });
            }
            _ => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Staged Servicing Artifacts",
                        "What will be created",
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            tint_strip(ui, SECTION_BLUE_BG, SECTION_BLUE, |ui| {
                                ui.label(
                                    RichText::new(
                                        "Outputs written safely into the build folder (source ISO/WIM/ESD stays untouched):",
                                    )
                                    .strong()
                                    .small(),
                                );
                                ui.add_space(6.0);
                                for item in [
                                    "firstboot/tweaks.reg (OS-filtered registry policies)",
                                    "firstboot/apply-firstboot.ps1 & .cmd runners",
                                    "firstboot/dism-offline-commands.txt",
                                    "firstboot/deep-removal.txt & debloat.txt",
                                    "firstboot/rust-tools.txt & README-BUILD.txt",
                                    "build-manifest.json (verified inventory)",
                                ] {
                                    ui.label(RichText::new(format!("• {item}")).small());
                                }
                            });
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Step 3.2: Stage & Verify",
                        "Generate and inspect outputs",
                        SECTION_GREEN,
                        SECTION_GREEN_BG,
                        |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Plan: {}\nOutput: {}",
                                    self.plan_path.trim(),
                                    self.resolved_build_dir().display()
                                ))
                                .color(TEXT_DIM)
                                .small(),
                            );
                            ui.add_space(12.0);
                            ui.columns(2, |pair| {
                                if primary_button(&mut pair[0], "Build Staging").clicked() {
                                    self.build();
                                }
                                pair[0].add_space(6.0);
                                if button(&mut pair[0], "Open Build Folder").clicked() {
                                    let dir = self.resolved_build_dir();
                                    self.open_folder(&dir, "build");
                                }

                                if button(&mut pair[1], "Verify Build").clicked() {
                                    self.verify_build();
                                }
                            });
                        },
                    );
                });
            }
        }

        step_footer(ui, &STEPS, &mut self.build_step, SECTION_GREEN);
    }

    fn tools_ui(&mut self, ui: &mut egui::Ui) {
        const STEPS: [&str; 3] = ["1. Host Diagnostics", "2. Reference Catalogs", "3. Image & Plan Utilities"];
        substage_bar(ui, &STEPS, &mut self.tools_step, SECTION_PURPLE, SECTION_PURPLE_BG);

        match self.tools_step {
            0 => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "System & Toolchain Checks",
                        "DISM, MSVC, SDK, Rust",
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            if action_tile(
                                ui,
                                "Run Host Doctor",
                                "Checks config tree, dism.exe, MSVC toolchain, Windows SDK, cargo, rustc, and winget readiness.",
                                SECTION_BLUE,
                                SECTION_BLUE_BG,
                            )
                            .clicked()
                            {
                                self.run_doctor();
                            }
                            if action_tile(
                                ui,
                                "Run Config Self-Checks",
                                "Validates all 20 presets, 26 keep tags, 52 Rust tools, protected services guardrails, and refusal rules.",
                                SECTION_TEAL,
                                SECTION_TEAL_BG,
                            )
                            .clicked()
                            {
                                self.run_checks();
                            }
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Boot Media & Config Folder",
                        "Verify extras & edit JSON",
                        SECTION_GREEN,
                        SECTION_GREEN_BG,
                        |ui| {
                            if action_tile(
                                ui,
                                "Verify Boot Media Files",
                                "Checks SHA-1 hashes and byte sizes for optional bootmedia files against boot-media.json.",
                                SECTION_GREEN,
                                SECTION_GREEN_BG,
                            )
                            .clicked()
                            {
                                self.verify_boot_media();
                            }
                            if action_tile(
                                ui,
                                "Open Config Directory",
                                "Opens G:\\WINWORK\\config in Windows File Explorer so you can inspect JSON definitions.",
                                SECTION_AMBER,
                                SECTION_AMBER_BG,
                            )
                            .clicked()
                            {
                                if let Ok(cfg) = &self.config {
                                    let root = cfg.root.clone();
                                    self.open_folder(&root, "config");
                                } else {
                                    self.fail("Config missing", "Config is not loaded.".to_string());
                                }
                            }
                        },
                    );
                });
            }
            1 => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Windows & Safety Catalogs",
                        "Display in Live Output",
                        SECTION_PURPLE,
                        SECTION_PURPLE_BG,
                        |ui| {
                            if action_tile(
                                ui,
                                "Support Matrix (Win 10 / 11)",
                                "Lists supported Windows builds, tiers, EOL dates, and edition matchers.",
                                SECTION_BLUE,
                                SECTION_BLUE_BG,
                            )
                            .clicked()
                            {
                                self.matrix_catalog();
                            }
                            if action_tile(
                                ui,
                                "All 20 Presets Summary",
                                "Lists all profiles from 'safe' & 'working' up to 'barebone', 'tiny', 'vm', 'custom', and 'unsafe-lab'.",
                                SECTION_TEAL,
                                SECTION_TEAL_BG,
                            )
                            .clicked()
                            {
                                self.presets_catalog();
                            }
                            if action_tile(
                                ui,
                                "Deep Removal Checklist (54)",
                                "Lists all T0–T5 components with MB savings, OS targets, and blocked status.",
                                SECTION_PURPLE,
                                SECTION_PURPLE_BG,
                            )
                            .clicked()
                            {
                                self.checklist_catalog();
                            }
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Companion Tools & Media Catalogs",
                        "Display in Live Output",
                        SECTION_TEAL,
                        SECTION_TEAL_BG,
                        |ui| {
                            if action_tile(
                                ui,
                                "Rust Tool Catalog (52)",
                                "Lists lightweight modern Rust/native companion utilities and WinRust policy.",
                                SECTION_GREEN,
                                SECTION_GREEN_BG,
                            )
                            .clicked()
                            {
                                self.rust_tools();
                            }
                            if action_tile(
                                ui,
                                "Windows Feature Replacements",
                                "Shows lightweight open-source strategies replacing heavy Windows shell/search bloat.",
                                SECTION_AMBER,
                                SECTION_AMBER_BG,
                            )
                            .clicked()
                            {
                                self.replacements_catalog();
                            }
                            if action_tile(
                                ui,
                                "Boot Media Extras Catalog",
                                "Lists supported recovery PE / multiboot extras and expected sizes.",
                                SECTION_BLUE,
                                SECTION_BLUE_BG,
                            )
                            .clicked()
                            {
                                self.boot_media();
                            }
                        },
                    );
                });
            }
            _ => {
                ui.columns(2, |cols| {
                    section_box(
                        &mut cols[0],
                        "Image Measurement",
                        "Uses active Inspect/Wizard path",
                        SECTION_BLUE,
                        SECTION_BLUE_BG,
                        |ui| {
                            if action_tile(
                                ui,
                                "Measure Active Image",
                                "Reports file container size, edition count, and total unpacked footprint across editions.",
                                SECTION_BLUE,
                                SECTION_BLUE_BG,
                            )
                            .clicked()
                            {
                                self.measure_image();
                            }
                        },
                    );

                    section_box(
                        &mut cols[1],
                        "Plan-Based Utilities",
                        "Uses active Plan JSON path",
                        SECTION_AMBER,
                        SECTION_AMBER_BG,
                        |ui| {
                            if action_tile(
                                ui,
                                "Preview Rust Install Steps",
                                "Previews winget/cargo/manual commands required by the active plan without executing anything.",
                                SECTION_AMBER,
                                SECTION_AMBER_BG,
                            )
                            .clicked()
                            {
                                self.rust_install_preview();
                            }
                            if action_tile(
                                ui,
                                "Stage Multiboot Output",
                                "Generates <plan>.multiboot/multiboot.txt when the plan includes a multiboot section.",
                                SECTION_PURPLE,
                                SECTION_PURPLE_BG,
                            )
                            .clicked()
                            {
                                self.stage_multiboot();
                            }
                        },
                    );
                });
            }
        }

        step_footer(ui, &STEPS, &mut self.tools_step, SECTION_PURPLE);
    }
}

fn main() -> eframe::Result<()> {
    let mut app = HybridKitGui::default();

    // Optional path: `hybridkit-gui <iso|wim|esd>`. It inspects the file at startup.
    if let Some(path) = std::env::args().nth(1) {
        app.path = path;
        app.inspect();
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([920.0, 620.0]),
        ..Default::default()
    };

    eframe::run_native(
        "HybridKit",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hybridkit-gui-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("make temp dir");
        dir
    }

    fn write_iso(path: &std::path::Path) {
        let mut bytes = vec![0u8; 2048 * 20];
        bytes[0x8000] = 1;
        bytes[0x8001..0x8006].copy_from_slice(b"CD001");
        bytes[0x8006] = 1;
        std::fs::write(path, bytes).expect("write test ISO");
    }

    fn app_for(dir: &std::path::Path) -> HybridKitGui {
        let iso = dir.join("win10.iso");
        write_iso(&iso);
        let mut app = HybridKitGui::default();
        assert!(app.config.is_ok(), "the repo config tree must load");
        app.path = iso.display().to_string();
        app.kind = "iso".to_string();
        app.preset = "safe".to_string();
        app.plan_path = dir.join("plan.json").display().to_string();
        app.build_dir = dir.join("out").display().to_string();
        app
    }

    #[test]
    fn the_default_build_folder_sits_beside_the_plan() {
        assert_eq!(default_build_dir("C:/x/plan.json"), "C:/x/plan.build");
        assert_eq!(default_build_dir("C:/x/plan"), "C:/x/plan.build");
    }

    #[test]
    fn the_wizard_makes_a_plan_that_the_build_applies() {
        let dir = temp_dir("flow");
        let mut app = app_for(&dir);
        app.debloat = "services".to_string();

        assert!(app.make_plan());
        assert!(
            app.status.starts_with("Plan written:"),
            "status: {}",
            app.status
        );
        assert!(dir.join("plan.json").is_file(), "plan file missing");
        assert!(
            app.lines.iter().any(|line| line == "preset: safe"),
            "lines: {:?}",
            app.lines
        );
        assert!(
            app.lines.iter().any(|line| line.contains("debloat: 6")),
            "lines: {:?}",
            app.lines
        );

        app.build();
        assert!(app.status.starts_with("Built in"), "status: {}", app.status);
        assert!(dir.join("out/firstboot/tweaks.reg").is_file());
        assert!(dir.join("out/firstboot/apply-firstboot.ps1").is_file());
        assert!(dir.join("out/firstboot/dism-offline-commands.txt").is_file());
        assert!(dir.join("out/firstboot/rust-tools.txt").is_file());
        assert!(dir.join("out/firstboot/debloat.txt").is_file());
        assert!(dir.join("out/build-manifest.json").is_file());

        app.verify_build();
        assert!(app.status.starts_with("Verified"), "status: {}", app.status);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_keep_tag_refuses_and_writes_no_plan() {
        let dir = temp_dir("badtag");
        let mut app = app_for(&dir);
        app.keep = "no-such-tag".to_string();

        assert!(!app.make_plan());

        assert_eq!(app.status, "The plan was not made");
        assert!(
            app.lines[0].contains("keep tag not in the config tree: no-such-tag"),
            "lines: {:?}",
            app.lines
        );
        assert!(!dir.join("plan.json").exists(), "no plan may be written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_image_index_is_refused() {
        let dir = temp_dir("badindex");
        let mut app = app_for(&dir);
        app.kind = "wim".to_string();
        app.index = "0".to_string();

        assert!(!app.make_plan());

        assert_eq!(app.status, "The plan was not made");
        assert!(
            app.lines[0].contains("image index must be 1 or more: 0"),
            "lines: {:?}",
            app.lines
        );
        assert!(!dir.join("plan.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_image_path_is_refused() {
        let dir = temp_dir("nopath");
        let mut app = app_for(&dir);
        app.path = "  ".to_string();

        assert!(!app.make_plan());

        assert_eq!(app.status, "The plan was not made");
        assert!(app.lines[0].contains("image path is empty"), "{:?}", app.lines);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_refused_plan_is_not_built() {
        let dir = temp_dir("refused");
        let mut app = app_for(&dir);
        app.preset = "unsafe-lab".to_string();
        assert!(app.make_plan());
        assert!(dir.join("plan.json").is_file());

        // A T5 plan is refused by the same rule as the CLI plan command.
        let text = std::fs::read_to_string(dir.join("plan.json")).unwrap();
        std::fs::write(
            dir.join("plan.json"),
            text.replace("\"T4\"", "\"T5\""),
        )
        .unwrap();

        app.build();

        assert_eq!(app.status, "Build failed");
        assert!(app.lines[0].contains("Refused: deep tier T5"), "{:?}", app.lines);
        assert!(!dir.join("out").exists(), "no build folder on a refusal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_plan_file_reports_a_build_error() {
        let dir = temp_dir("noplan");
        let mut app = app_for(&dir);
        app.plan_path = dir.join("no-such.json").display().to_string();

        app.build();

        assert_eq!(app.status, "Build failed");
        assert!(app.lines[0].contains("cannot read"), "{:?}", app.lines);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tools_tab_functions_work_without_the_window() {
        let dir = temp_dir("tools");
        let mut app = app_for(&dir);

        app.rust_tools();
        assert!(app.lines.iter().any(|line| line.contains("winrust")), "{:?}", app.lines);

        assert!(app.make_plan());
        app.rust_install_preview();
        assert_eq!(app.status, "Install steps listed");
        assert!(
            app.lines.iter().any(|line| line.contains("winget install --id")),
            "{:?}",
            app.lines
        );
        assert!(
            app.lines.iter().any(|line| line.contains("Nothing was run")),
            "{:?}",
            app.lines
        );

        app.boot_media();
        assert!(app.lines.iter().any(|line| line.contains("win10pe")), "{:?}", app.lines);

        app.checklist_catalog();
        assert!(app.lines.iter().any(|line| line.contains("appx.xbox")));

        app.replacements_catalog();
        assert!(app.lines.iter().any(|line| line.contains("explorer-shell")));

        app.matrix_catalog();
        assert!(app.lines.iter().any(|line| line.contains("win10_1903_22H2")));

        app.presets_catalog();
        assert!(app.lines.iter().any(|line| line.contains("barebone")));

        app.measure_image();
        assert!(app.status.starts_with("Measured"), "{}", app.status);
        assert!(app.lines.iter().any(|line| line.contains("file size:")), "{:?}", app.lines);

        app.run_checks();
        assert!(app.status.contains("checks passed"), "{}", app.status);
        assert!(app.lines.iter().all(|line| line.starts_with("ok  ")), "{:?}", app.lines);

        app.run_doctor();
        assert!(app.lines.iter().any(|line| line.contains("dism:")), "{:?}", app.lines);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn multiboot_stages_the_plan_lines_beside_the_plan() {
        let dir = temp_dir("multiboot");
        let mut app = app_for(&dir);
        assert!(app.make_plan());
        assert!(app.status.starts_with("Plan written:"), "{}", app.status);

        // The wizard writes no multiboot section.
        app.stage_multiboot();
        assert_eq!(app.status, "Multiboot failed");
        assert!(app.lines[0].contains("no multiboot section"), "{:?}", app.lines);

        let plan_file = dir.join("plan.json");
        let text = std::fs::read_to_string(&plan_file).unwrap();
        std::fs::write(
            &plan_file,
            text.replace(
                "\"multiboot\": null",
                "\"multiboot\": {\"mode\": \"separate\", \"sources\": [\"win10_1903_22H2\"]}",
            ),
        )
        .unwrap();

        app.stage_multiboot();
        assert!(app.status.starts_with("Multiboot staged"), "{}", app.status);
        let file = dir.join("plan.multiboot/multiboot.txt");
        let text = std::fs::read_to_string(&file).expect("multiboot.txt");
        assert!(text.contains("mode: separate"), "{text}");
        assert!(text.contains("Windows 10 1903 to 22H2"), "{text}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_image_leaves_no_build_folder() {
        let dir = temp_dir("noimage");
        let mut app = app_for(&dir);
        assert!(app.make_plan());
        assert!(dir.join("plan.json").is_file());
        std::fs::remove_file(dir.join("win10.iso")).unwrap();

        app.build();

        assert_eq!(app.status, "Build failed");
        assert!(!dir.join("out").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn customizer_and_plan_reload_work() {
        let dir = temp_dir("custom");
        let mut app = app_for(&dir);
        app.preset = "custom".to_string();
        app.profile_override = "extreme".to_string();
        app.target_os = "win11".to_string();
        app.custom_mode = true;
        app.custom_tier = "T3".to_string();
        app.custom_deep = vec!["appx.xbox".to_string(), "payload.help".to_string()];
        app.custom_tweaks = vec!["AllowTelemetry".to_string()];
        app.custom_tools = vec!["ripgrep".to_string()];
        app.custom_multiboot_enabled = true;
        app.custom_multiboot_sources = vec!["win10_1903_22H2".to_string()];
        app.reset_base = true;

        assert!(app.make_plan(), "custom plan failed: {:?}", app.lines);
        assert!(dir.join("plan.json").is_file());

        // Reload into a fresh GUI instance.
        let mut reloaded = HybridKitGui {
            plan_path: app.plan_path.clone(),
            ..Default::default()
        };
        reloaded.load_plan_into_wizard();
        assert_eq!(reloaded.status, "Plan loaded into Wizard");
        assert_eq!(reloaded.preset, "custom");
        assert_eq!(reloaded.profile_override, "extreme");
        assert_eq!(reloaded.target_os, "win11");
        assert_eq!(reloaded.custom_tier, "T3");
        assert_eq!(reloaded.custom_deep, vec!["appx.xbox", "payload.help"]);
        assert_eq!(reloaded.custom_tools, vec!["ripgrep"]);
        assert!(reloaded.custom_multiboot_enabled);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn csv_toggle_and_preview_work() {
        let mut raw = "store, fonts".to_string();
        toggle_csv_token(&mut raw, "Store", false);
        assert_eq!(raw, "fonts");
        toggle_csv_token(&mut raw, "hibernation", false);
        assert_eq!(raw, "fonts, hibernation");

        let dir = temp_dir("preview");
        let mut app = app_for(&dir);
        app.preset = "laptop".to_string();
        app.preview_wizard_plan();
        assert_eq!(app.status, "Plan preview ready");
        assert!(!dir.join("plan.json").exists(), "preview must not write");
        assert!(app.lines.iter().any(|l| l.contains("safety: safe")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn multistage_flow_transitions_and_preset_multiboot_work() {
        let dir = temp_dir("steps");
        let mut app = app_for(&dir);

        assert_eq!(app.inspect_step, 0);
        app.inspect();
        assert_eq!(app.inspect_step, 1);

        app.use_edition_in_wizard(1);
        assert_eq!(app.tab, Tab::Wizard);
        assert_eq!(app.wizard_step, 1);

        app.custom_multiboot_enabled = true;
        app.custom_multiboot_sources = vec!["win11_24H2_26H2".to_string()];
        assert!(app.make_plan(), "multiboot plan failed: {:?}", app.lines);

        app.load_plan_into_wizard();
        assert_eq!(app.tab, Tab::Wizard);
        assert_eq!(app.wizard_step, 6);

        // Changing Rust profile must immediately resync custom_tools even in custom mode.
        app.set_rust_choice("all");
        assert!(app.custom_tools.contains(&"winrust".to_string()));
        app.set_rust_choice("none");
        assert!(app.custom_tools.is_empty());
        assert!(app.make_plan(), "none-rust plan failed: {:?}", app.lines);

        assert!(app.show_output);
        app.show_output = false;
        assert!(!app.show_output);
        assert_eq!(hybridkit_core::tool_author(), "Dr. Sohil Momin");
        assert_eq!(hybridkit_core::tool_website(), "https://drsamonline.github.com");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
