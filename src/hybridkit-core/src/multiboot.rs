//! Multiboot disk model.
//!
//! The model and the staging step live here, in core. The staging step writes
//! `multiboot.txt` into a folder. It does not write a disk or an ISO.

use std::path::{Path, PathBuf};

use crate::config::ConfigSet;
use crate::plan::Plan;

/// Multiboot mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultibootMode {
    Separate,
    Combined,
}

impl MultibootMode {
    pub const ALL: [MultibootMode; 2] = [MultibootMode::Separate, MultibootMode::Combined];

    pub fn name(&self) -> &'static str {
        match self {
            MultibootMode::Separate => "separate",
            MultibootMode::Combined => "combined",
        }
    }

    /// Parse a mode name. Only `separate` and `combined` are accepted.
    pub fn parse(text: &str) -> Option<MultibootMode> {
        MultibootMode::ALL
            .into_iter()
            .find(|mode| mode.name() == text)
    }
}

/// What the staging step wrote.
#[derive(Debug)]
pub struct MultibootReport {
    pub out_dir: PathBuf,
    pub file: PathBuf,
    pub lines: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum MultibootError {
    #[error("the plan has no multiboot section; add one to the plan first")]
    NoMultiboot,

    #[error("multiboot mode not supported: {0}; use separate or combined")]
    BadMode(String),

    #[error("cannot write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// The multiboot plan as text lines. Does not write anything.
pub fn lines(plan: &Plan, config: &ConfigSet) -> Result<Vec<String>, MultibootError> {
    let Some(multiboot) = &plan.multiboot else {
        return Err(MultibootError::NoMultiboot);
    };
    let Some(mode) = MultibootMode::parse(&multiboot.mode) else {
        return Err(MultibootError::BadMode(multiboot.mode.clone()));
    };

    let mut lines = vec![format!("mode: {}", mode.name())];
    lines.push(format!("sources ({}):", multiboot.sources.len()));
    for id in &multiboot.sources {
        match config.versions.iter().find(|version| &version.id == id) {
            Some(version) => lines.push(format!(
                "  {}: {} (build {}-{}, tier {})",
                version.id, version.name, version.build_min, version.build_max, version.tier
            )),
            None => lines.push(format!("  {id}: not in the support matrix")),
        }
    }
    if let Some(boot) = &plan.boot_media {
        if !boot.extras.is_empty() {
            lines.push(format!("boot extras: {}", boot.extras.join(", ")));
        }
    }
    lines.push("wimboot: supply wimboot/wimboot.efi yourself in the bootmedia folder".to_string());
    lines.push(
        "Note: this command writes multiboot.txt only. It does not write a disk or an ISO."
            .to_string(),
    );
    Ok(lines)
}

/// Write the multiboot plan lines to `<out_dir>/multiboot.txt`.
///
/// The plan must already pass `plan::validate` and `plan::validate_ids`.
pub fn run(
    plan: &Plan,
    config: &ConfigSet,
    out_dir: &Path,
) -> Result<MultibootReport, MultibootError> {
    let lines = lines(plan, config)?;

    std::fs::create_dir_all(out_dir).map_err(|source| MultibootError::Write {
        path: out_dir.to_path_buf(),
        source,
    })?;
    let file = out_dir.join("multiboot.txt");
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&file, text).map_err(|source| MultibootError::Write {
        path: file.clone(),
        source,
    })?;

    Ok(MultibootReport {
        out_dir: out_dir.to_path_buf(),
        file,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConfigRoot;
    use crate::plan::{
        BootMediaPlan, DeepPlan, DeepTier, ImagePlan, MultibootPlan, Plan, RustPlan,
    };

    fn config() -> ConfigSet {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        ConfigRoot::new(path).load().expect("the repo tree must load")
    }

    fn plan(multiboot: Option<MultibootPlan>) -> Plan {
        let config = config();
        Plan {
            version: config.schema_version.clone(),
            preset: None,
            profile: "lean".to_string(),
            image: ImagePlan {
                path: "G:/iso/win10.iso".to_string(),
                index: None,
                kind: "iso".to_string(),
                target_os: "auto".to_string(),
            },
            tweaks: Vec::new(),
            debloat: Vec::new(),
            deep: DeepPlan {
                tier: DeepTier::T0,
                items: Vec::new(),
            },
            rust: RustPlan {
                enabled: false,
                tools: Vec::new(),
            },
            boot_media: Some(BootMediaPlan {
                extras: vec!["win10pe".to_string()],
            }),
            multiboot,
            keep_tags: None,
            reset_base: false,
        }
    }

    #[test]
    fn parses_only_the_two_modes() {
        assert_eq!(
            MultibootMode::parse("separate"),
            Some(MultibootMode::Separate)
        );
        assert_eq!(
            MultibootMode::parse("combined"),
            Some(MultibootMode::Combined)
        );
        assert_eq!(MultibootMode::parse("raid"), None);
    }

    #[test]
    fn a_plan_without_multiboot_is_refused() {
        let error = lines(&plan(None), &config()).expect_err("no multiboot section");
        assert!(matches!(error, MultibootError::NoMultiboot));
    }

    #[test]
    fn run_writes_the_multiboot_lines_to_a_folder() {
        let dir = std::env::temp_dir().join("hybridkit-multiboot-test");
        let _ = std::fs::remove_dir_all(&dir);
        let out = dir.join("out");

        let plan = plan(Some(MultibootPlan {
            mode: "separate".to_string(),
            sources: vec!["win10_1903_22H2".to_string(), "win11_24H2_26H2".to_string()],
        }));
        let report = run(&plan, &config(), &out).expect("staging must run");

        let text = std::fs::read_to_string(&report.file).expect("multiboot.txt");
        assert!(text.contains("mode: separate"), "{text}");
        assert!(text.contains("Windows 10 1903 to 22H2"), "{text}");
        assert!(text.contains("boot extras: win10pe"), "{text}");
        assert!(text.contains("does not write a disk or an ISO"), "{text}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_mode_is_refused_even_before_plan_checks() {
        let error = lines(
            &plan(Some(MultibootPlan {
                mode: "raid".to_string(),
                sources: Vec::new(),
            })),
            &config(),
        )
        .expect_err("unknown mode");
        assert!(matches!(error, MultibootError::BadMode(_)));
    }
}
