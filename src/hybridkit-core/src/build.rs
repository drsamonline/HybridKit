//! Build: carry out the steps of a validated plan into a build folder.
//!
//! The build never touches the source image. It probes the image, writes the
//! first-boot files the plan asks for, and writes `build-manifest.json` with
//! every step. Mounting and changing the image is a later step.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::audit::AuditLog;
use crate::config::{disabled_service_name, ConfigSet, RegChange};
use crate::image;
use crate::plan::{self, Plan};

/// One step as written to the manifest.
#[derive(Debug, Clone, Serialize)]
pub struct ManifestStep {
    pub action: String,
    pub intended: String,
    pub actual: String,
    pub ok: bool,
}

/// `build-manifest.json`: what the build read, wrote and noted.
#[derive(Debug, Serialize)]
pub struct BuildManifest {
    pub plan_version: String,
    pub preset: Option<String>,
    pub profile: String,
    pub image: String,
    pub image_kind: String,
    pub image_index: Option<u32>,
    pub deep_tier: String,
    pub deep_items: usize,
    pub tweaks: usize,
    pub rust_tools: usize,
    pub files: Vec<String>,
    pub steps: Vec<ManifestStep>,
}

#[derive(Debug)]
pub struct BuildReport {
    pub out_dir: PathBuf,
    pub manifest: BuildManifest,
}

#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    #[error(transparent)]
    Image(#[from] image::ImageError),

    #[error("{0}")]
    Unsupported(String),

    #[error("cannot write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("cannot encode manifest: {reason}")]
    Encode { reason: String },
}

/// Carry out a validated plan into `out_dir`.
///
/// The plan must already pass `plan::validate` and `plan::validate_ids`.
pub fn run(plan: &Plan, config: &ConfigSet, out_dir: &Path) -> Result<BuildReport, BuildError> {
    // Probe first, so a bad image leaves no build folder behind.
    let info = image::probe(&plan.image.path)?;

    let mut audit = AuditLog::new();
    let mut files: Vec<String> = Vec::new();

    audit.record(
        "probe-image",
        format!("read {}", plan.image.path),
        format!("{}, {}", info.kind.label(), image::format_size(info.size_bytes)),
        true,
    );

    let firstboot = out_dir.join("firstboot");
    std::fs::create_dir_all(&firstboot).map_err(|source| BuildError::Write {
        path: out_dir.to_path_buf(),
        source,
    })?;

    // Registry tweaks -> firstboot/tweaks.reg
    if plan.tweaks.is_empty() {
        audit.record(
            "registry-tweaks",
            "apply the registry changes",
            "skipped: no tweaks in the plan",
            true,
        );
    } else {
        let (registry, registry_count) = registry_script(plan, config)?;
        write_file(out_dir, "firstboot/tweaks.reg", &registry, &mut files)?;
        audit.record(
            "registry-tweaks",
            format!("apply {} selected registry changes", plan.tweaks.len()),
            format!("{registry_count} changes in firstboot/tweaks.reg"),
            true,
        );
    }

    // Deep removal items -> firstboot/deep-removal.txt
    let deep_lines: Vec<String> = plan
        .deep
        .items
        .iter()
        .map(|item| format!("{}\t{}", item.id, item.tier.label()))
        .collect();
    stage_lines(
        out_dir,
        &mut audit,
        &mut files,
        Step {
            action: "deep-removal",
            file: "firstboot/deep-removal.txt",
            intended: "list the deep removal items",
            skipped: "no deep items in the plan",
            unit: ("item", "items"),
        },
        deep_lines,
    )?;

    // Debloat items -> firstboot/debloat.txt
    stage_lines(
        out_dir,
        &mut audit,
        &mut files,
        Step {
            action: "debloat",
            file: "firstboot/debloat.txt",
            intended: "list the debloat items",
            skipped: "no debloat items in the plan",
            unit: ("item", "items"),
        },
        plan.debloat.iter().map(|item| item.to_string()).collect(),
    )?;

    // Rust tools -> firstboot/rust-tools.txt
    let rust_lines: Vec<String> = if plan.rust.enabled {
        plan.rust.tools.iter().map(|tool| tool.to_string()).collect()
    } else {
        Vec::new()
    };
    stage_lines(
        out_dir,
        &mut audit,
        &mut files,
        Step {
            action: "rust-tools",
            file: "firstboot/rust-tools.txt",
            intended: "list the Rust tools",
            skipped: "no Rust tools in the plan",
            unit: ("tool", "tools"),
        },
        rust_lines.clone(),
    )?;
    if !rust_lines.is_empty() {
        let steps = crate::rust_tools::install_steps(plan, config)
            .map_err(|error| BuildError::Unsupported(error.to_string()))?;
        let install_ps1 = rust_install_ps1(&steps);
        write_file(
            out_dir,
            "firstboot/install-rust-tools.ps1",
            &install_ps1,
            &mut files,
        )?;
        audit.record(
            "rust-install",
            "stage Rust tool installer script",
            format!(
                "{} step(s) in firstboot/install-rust-tools.ps1",
                steps.len()
            ),
            true,
        );
    }

    // Stage first-boot runner scripts, offline DISM command guide, and summary.
    let ps1 = firstboot_ps1(plan, config);
    write_file(out_dir, "firstboot/apply-firstboot.ps1", &ps1, &mut files)?;
    let cmd = "@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0apply-firstboot.ps1\" %*\r\n";
    write_file(out_dir, "firstboot/apply-firstboot.cmd", cmd, &mut files)?;
    let dism_guide = dism_offline_commands(plan, config);
    write_file(
        out_dir,
        "firstboot/dism-offline-commands.txt",
        &dism_guide,
        &mut files,
    )?;
    let readme = build_readme(plan, config);
    write_file(out_dir, "firstboot/README-BUILD.txt", &readme, &mut files)?;
    audit.record(
        "firstboot-runner",
        "stage first-boot runner scripts",
        "staged apply-firstboot.ps1, apply-firstboot.cmd, dism-offline-commands.txt, README-BUILD.txt",
        true,
    );

    // Things the build notes but does not apply.
    let keep = match &plan.keep_tags {
        Some(tags) if !tags.is_empty() => format!("kept: {}", tags.join(", ")),
        _ => "none".to_string(),
    };
    audit.record("keep-tags", "note the keep tags", keep, true);

    let extras = match &plan.boot_media {
        Some(boot) if !boot.extras.is_empty() => {
            format!("listed for the media step: {}", boot.extras.join(", "))
        }
        _ => "none".to_string(),
    };
    audit.record("boot-extras", "note the boot extras", extras, true);

    if let Some(multiboot) = &plan.multiboot {
        audit.record(
            "multiboot",
            "note the multiboot plan",
            format!(
                "listed for the multiboot command: {} mode, {} sources",
                multiboot.mode,
                multiboot.sources.len()
            ),
            true,
        );
    }

    files.push("build-manifest.json".to_string());
    audit.record(
        "manifest",
        "write build-manifest.json",
        "build-manifest.json",
        true,
    );

    let manifest = BuildManifest {
        plan_version: plan.version.clone(),
        preset: plan.preset.clone(),
        profile: plan.profile.clone(),
        image: plan.image.path.clone(),
        image_kind: plan.image.kind.clone(),
        image_index: plan.image.index,
        deep_tier: plan.deep.tier.label().to_string(),
        deep_items: plan.deep.items.len(),
        tweaks: plan.tweaks.len(),
        rust_tools: if plan.rust.enabled {
            plan.rust.tools.len()
        } else {
            0
        },
        files: files.clone(),
        steps: audit
            .entries()
            .iter()
            .map(|entry| ManifestStep {
                action: entry.action.clone(),
                intended: entry.intended.clone(),
                actual: entry.actual.clone(),
                ok: entry.ok,
            })
            .collect(),
    };

    let json = serde_json::to_string_pretty(&manifest).map_err(|error| BuildError::Encode {
        reason: error.to_string(),
    })?;
    write_raw(out_dir, "build-manifest.json", &format!("{json}\n"))?;

    Ok(BuildReport {
        out_dir: out_dir.to_path_buf(),
        manifest,
    })
}

/// The steps, folder, files and limit note as text lines. The CLI and the GUI
/// print the same lines.
pub fn report_lines(report: &BuildReport) -> Vec<String> {
    let mut lines = vec!["Steps:".to_string()];
    for step in &report.manifest.steps {
        lines.push(format!("  {:<16}{}", step.action, step.actual));
    }
    lines.push(format!("Build folder: {}", report.out_dir.display()));
    lines.push(format!("Files: {}", report.manifest.files.join(", ")));
    lines.push(
        "Note: this build writes the first-boot files and the manifest. It does not mount or change the image."
            .to_string(),
    );
    lines
}

/// Fixed text for one list step.
struct Step {
    action: &'static str,
    file: &'static str,
    intended: &'static str,
    skipped: &'static str,
    unit: (&'static str, &'static str),
}

/// Write one line per item to `step.file`, or record a skip when there are no
/// items.
fn stage_lines(
    out_dir: &Path,
    audit: &mut AuditLog,
    files: &mut Vec<String>,
    step: Step,
    lines: Vec<String>,
) -> Result<(), BuildError> {
    if lines.is_empty() {
        audit.record(
            step.action,
            step.intended,
            format!("skipped: {}", step.skipped),
            true,
        );
        return Ok(());
    }

    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    write_file(out_dir, step.file, &text, files)?;
    let count = lines.len();
    let unit = if count == 1 { step.unit.0 } else { step.unit.1 };
    audit.record(
        step.action,
        step.intended,
        format!("{count} {unit} in {}", step.file),
        true,
    );
    Ok(())
}

fn write_file(
    out_dir: &Path,
    name: &str,
    text: &str,
    files: &mut Vec<String>,
) -> Result<(), BuildError> {
    write_raw(out_dir, name, text)?;
    files.push(name.to_string());
    Ok(())
}

fn write_raw(out_dir: &Path, name: &str, text: &str) -> Result<(), BuildError> {
    let path = out_dir.join(name);
    std::fs::write(&path, text).map_err(|source| BuildError::Write { path, source })
}

/// Build a `.reg` script for the registry changes the plan names, and count
/// the changes it holds.
///
/// Only applies `extreme.json` changes when `plan.profile == "extreme"`, and
/// lets `extreme.json` override matching `(path, name)` entries from `tweaks.json`.
fn registry_script(plan: &Plan, config: &ConfigSet) -> Result<(String, usize), BuildError> {
    let mut entries: Vec<(String, String, String)> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();

    for (hive_key, root, changes) in config.hive_iter(plan.profile == "extreme") {
        for change in changes {
            if !change.supports_os(&plan.image.target_os) {
                continue;
            }
            if !plan::tweak_selected(&plan.tweaks, hive_key, &change.key, &change.name) {
                continue;
            }
            if hive_key == "system" {
                if let Some(svc) = disabled_service_name(change) {
                    if config
                        .protected_services
                        .iter()
                        .any(|item| item.eq_ignore_ascii_case(svc))
                    {
                        return Err(BuildError::Unsupported(format!(
                            "Refused: protected service {svc} cannot be disabled"
                        )));
                    }
                }
            }

            let path = format!("{root}\\{}", change.key);
            let id = format!("{path}\0{}", change.name);
            let value = reg_value(change)?;
            if let Some(&idx) = positions.get(&id) {
                entries[idx].2 = value;
            } else {
                positions.insert(id, entries.len());
                entries.push((path, change.name.clone(), value));
            }
        }
    }

    let mut text = String::from("Windows Registry Editor Version 5.00\r\n");
    for (path, name, value) in &entries {
        text.push_str(&format!("\r\n[{path}]\r\n\"{name}\"={value}\r\n"));
    }

    Ok((text, entries.len()))
}

/// Generate a reference list of offline DISM servicing commands matching the
/// plan's deep-removal and debloat targets.
fn dism_offline_commands(plan: &Plan, config: &ConfigSet) -> String {
    let mut lines = vec![
        format!(
            "# Offline DISM reference for {} ({}, {})",
            plan.image.path,
            plan.profile,
            plan.deep.tier.label()
        ),
        format!(
            "dism /Mount-Image /ImageFile:\"{}\" /Index:{} /MountDir:C:\\Mount",
            plan.image.path,
            plan.image.index.unwrap_or(1)
        ),
    ];

    for item in &plan.deep.items {
        let Some(meta) = config.checklist_items.iter().find(|c| c.id == item.id) else {
            continue;
        };
        if !meta.supports_os(&plan.image.target_os) {
            lines.push(format!(
                "# skipped {} (targets {:?}, plan is {})",
                meta.id, meta.os, plan.image.target_os
            ));
            continue;
        }
        let cmd = match meta.kind.as_str() {
            "appx" => format!(
                "powershell -Command \"Get-AppxProvisionedPackage -Path C:\\Mount | Where-Object DisplayName -like '{}' | Remove-AppxProvisionedPackage -Path C:\\Mount\"",
                meta.target
            ),
            "capability" => format!(
                "dism /Image:C:\\Mount /Remove-Capability /CapabilityName:{}",
                meta.target
            ),
            "feature" => format!(
                "dism /Image:C:\\Mount /Disable-Feature /FeatureName:{} /Remove",
                meta.target
            ),
            _ => format!("# {} ({}) -> {}", meta.id, meta.kind, meta.target),
        };
        lines.push(cmd);
    }

    if plan.reset_base && crate::deep::reset_base_allowed(plan.deep.tier) {
        lines.push(
            "dism /Image:C:\\Mount /Cleanup-Image /StartComponentCleanup /ResetBase".to_string(),
        );
    }
    lines.push("dism /Unmount-Image /MountDir:C:\\Mount /Commit".to_string());
    lines.join("\r\n") + "\r\n"
}

/// Verify that a previously staged build directory has a valid
/// `build-manifest.json` and every listed artifact file on disk.
pub fn verify_build_dir(build_dir: &Path) -> Result<Vec<String>, BuildError> {
    let manifest_path = build_dir.join("build-manifest.json");
    let text = std::fs::read_to_string(&manifest_path).map_err(|source| BuildError::Write {
        path: manifest_path.clone(),
        source,
    })?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| BuildError::Encode {
            reason: format!("invalid build-manifest.json: {error}"),
        })?;
    let files = value["files"]
        .as_array()
        .ok_or_else(|| BuildError::Unsupported("build-manifest.json has no files array".into()))?;

    let mut lines = vec![format!("Build verification in {}:", build_dir.display())];
    let mut missing = 0usize;
    for entry in files {
        let Some(rel) = entry.as_str() else {
            continue;
        };
        let target = build_dir.join(rel);
        if target.is_file() {
            let len = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
            lines.push(format!("  ok   {rel} ({len} bytes)"));
        } else {
            missing += 1;
            lines.push(format!("  MISS {rel}"));
        }
    }
    if missing > 0 {
        return Err(BuildError::Unsupported(format!(
            "{missing} file(s) listed in build-manifest.json are missing in {}",
            build_dir.display()
        )));
    }
    Ok(lines)
}

fn firstboot_ps1(plan: &Plan, config: &ConfigSet) -> String {
    let protected_list = config
        .protected_services
        .iter()
        .map(|s| format!("'{}'", s.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ");

    format!(
        r#"# HybridKit First-Boot Runner (staged for profile: {profile}, tier: {tier})
#Requires -RunAsAdministrator
param([switch]$SkipRust)
$ErrorActionPreference = 'Continue'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$LogFile = Join-Path $Here 'firstboot.log'
$ProtectedServices = @({protected_list})

function Write-Log([string]$Message) {{
    $line = "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $Message"
    $line | Tee-Object -FilePath $LogFile -Append
}}

Write-Log "HybridKit first-boot starting (profile={profile}, tier={tier})"

$RegFile = Join-Path $Here 'tweaks.reg'
if (Test-Path $RegFile) {{
    Write-Log "Applying registry tweaks from $RegFile"
    & reg.exe import $RegFile 2>&1 | Out-String | Write-Log
}}

$DebloatFile = Join-Path $Here 'debloat.txt'
if (Test-Path $DebloatFile) {{
    foreach ($item in (Get-Content $DebloatFile | Where-Object {{ $_.Trim() -ne '' }})) {{
        if ($ProtectedServices -contains $item) {{
            Write-Log "SKIP protected service: $item"
            continue
        }}
        if ($item.StartsWith('\')) {{
            Write-Log "Disabling scheduled task: $item"
            & schtasks.exe /Change /TN $item /Disable 2>&1 | Out-Null
        }} elseif (Get-Service -Name $item -ErrorAction SilentlyContinue) {{
            Write-Log "Disabling service: $item"
            Set-Service -Name $item -StartupType Disabled -ErrorAction SilentlyContinue
        }} else {{
            Write-Log "Debloat item queued: $item"
            Get-AppxProvisionedPackage -Online | Where-Object {{ $_.DisplayName -like "*$item*" }} | Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Out-Null
        }}
    }}
}}

$RustScript = Join-Path $Here 'install-rust-tools.ps1'
if (-not $SkipRust -and (Test-Path $RustScript)) {{
    Write-Log "Running companion Rust tools script ($RustScript)"
    & $RustScript 2>&1 | Out-String | Write-Log
}}

Write-Log "HybridKit first-boot finished."
"#,
        profile = plan.profile,
        tier = plan.deep.tier.label(),
    )
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn rust_install_ps1(steps: &[crate::rust_tools::ToolInstall]) -> String {
    let mut out = String::from(
        "# HybridKit Companion Rust Tools Installer\r\n\
$ErrorActionPreference = 'Continue'\r\n\
$HasWinget = [bool](Get-Command winget -ErrorAction SilentlyContinue)\r\n\
$HasCargo = [bool](Get-Command cargo -ErrorAction SilentlyContinue)\r\n\r\n",
    );

    for step in steps {
        match &step.step {
            crate::rust_tools::InstallStep::Run { program, args } if program == "winget" => {
                let joined = args
                    .iter()
                    .map(|a| ps_quote(a))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!(
                    "# {id} ({name})\r\n\
if ($HasWinget) {{\r\n\
    Write-Host \"[winget] Installing {id}...\"\r\n\
    & winget {joined} --accept-package-agreements --accept-source-agreements\r\n\
}} else {{\r\n\
    Write-Warning \"winget not found; skipping {id}\"\r\n\
}}\r\n\r\n",
                    id = step.id,
                    name = step.name
                ));
            }
            crate::rust_tools::InstallStep::Run { program, args } => {
                let joined = args
                    .iter()
                    .map(|a| ps_quote(a))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!(
                    "# {id} ({name})\r\n\
if ($HasCargo -or ({prog_q} -ne 'cargo')) {{\r\n\
    Write-Host \"[{program}] Installing {id}...\"\r\n\
    & {prog_q} {joined}\r\n\
}} else {{\r\n\
    Write-Warning \"cargo not found; skipping {id}\"\r\n\
}}\r\n\r\n",
                    id = step.id,
                    name = step.name,
                    prog_q = ps_quote(program),
                ));
            }
            crate::rust_tools::InstallStep::Manual {
                repo,
                asset,
                folder,
            } => {
                out.push_str(&format!(
                    "# {id} ({name}) — manual release download\r\n\
Write-Host \"[manual] {id}: download asset matching '{asset}' from https://github.com/{repo}/releases into {folder}\"\r\n\r\n",
                    id = step.id,
                    name = step.name,
                ));
            }
        }
    }
    out
}

fn build_readme(plan: &Plan, config: &ConfigSet) -> String {
    let analysis = plan::analyze(plan, config);
    let mut lines = vec![
        format!("HybridKit Build Summary ({})", crate::tool_version()),
        "==========================================".to_string(),
    ];
    lines.extend(plan::summary_lines(plan));
    lines.extend(analysis.lines());
    lines.push(String::new());
    lines.push("Files staged in firstboot/:".to_string());
    lines.push("  apply-firstboot.cmd   - Admin launcher for first-boot scripts".to_string());
    lines.push("  apply-firstboot.ps1   - Registry + debloat runner with protected-service guard".to_string());
    lines.push("  tweaks.reg            - Selected registry policy and service settings".to_string());
    lines.push("  deep-removal.txt      - Checklist deep-removal targets (T5 refused)".to_string());
    lines.push("  debloat.txt           - AppX, features, tasks and non-protected services".to_string());
    lines.push("  rust-tools.txt        - Selected Rust companion tools".to_string());
    lines.push("  install-rust-tools.ps1 - Staged Rust tool installer script (winget/cargo/manual)".to_string());
    lines.join("\r\n") + "\r\n"
}

fn reg_value(change: &RegChange) -> Result<String, BuildError> {
    match change.value_type.as_str() {
        "REG_DWORD" => {
            let Some(number) = change.value.as_u64() else {
                return Err(BuildError::Unsupported(format!(
                    "registry change {} has a REG_DWORD value that is not a number",
                    change.name
                )));
            };
            let Ok(dword) = u32::try_from(number) else {
                return Err(BuildError::Unsupported(format!(
                    "registry change {} has a REG_DWORD value exceeding 32 bits: {number}",
                    change.name
                )));
            };
            Ok(format!("dword:{dword:08x}"))
        }
        "REG_QWORD" => {
            let Some(number) = change.value.as_u64() else {
                return Err(BuildError::Unsupported(format!(
                    "registry change {} has a REG_QWORD value that is not a number",
                    change.name
                )));
            };
            let bytes = number
                .to_le_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(",");
            Ok(format!("hex(b):{bytes}"))
        }
        "REG_SZ" => {
            let Some(value) = change.value.as_str() else {
                return Err(BuildError::Unsupported(format!(
                    "registry change {} has a REG_SZ value that is not a string",
                    change.name
                )));
            };
            let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
            Ok(format!("\"{escaped}\""))
        }
        "REG_EXPAND_SZ" => {
            let Some(value) = change.value.as_str() else {
                return Err(BuildError::Unsupported(format!(
                    "registry change {} has a REG_EXPAND_SZ value that is not a string",
                    change.name
                )));
            };
            let hex_bytes = value
                .encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(|unit| unit.to_le_bytes())
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(",");
            Ok(format!("hex(2):{hex_bytes}"))
        }
        other => Err(BuildError::Unsupported(format!(
            "registry change {} has an unsupported type: {other}",
            change.name
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConfigRoot;
    use crate::wizard::{build_plan, WizardChoices};

    const ISO_SIGNATURE: &[u8; 5] = b"CD001";

    fn config() -> ConfigSet {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        ConfigRoot::new(path).load().expect("the repo tree must load")
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hybridkit-build-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn write_iso(path: &Path) {
        let mut bytes = vec![0u8; 2048 * 20];
        bytes[0x8000] = 1;
        bytes[0x8001..0x8006].copy_from_slice(ISO_SIGNATURE);
        bytes[0x8006] = 1;
        std::fs::write(path, bytes).expect("write test ISO");
    }

    fn plan_for(preset: &str, iso: &Path) -> Plan {
        plan_with_rust(preset, iso, None)
    }

    fn plan_with_rust(preset: &str, iso: &Path, rust: Option<&str>) -> Plan {
        let config = config();
        let choices = WizardChoices {
            kind: "iso".to_string(),
            path: iso.to_string_lossy().to_string(),
            preset: preset.to_string(),
            rust: rust.map(str::to_string),
            boot_extras: vec!["win10pe".to_string()],
            ..Default::default()
        };
        build_plan(&choices, &config).expect("preset must build")
    }

    #[test]
    fn a_safe_plan_writes_first_boot_files_and_a_manifest() {
        let dir = temp_dir("safe");
        let iso = dir.join("win10.iso");
        std::fs::create_dir_all(&dir).unwrap();
        write_iso(&iso);
        let out = dir.join("out");

        let config = config();
        let plan = plan_for("safe", &iso);
        let report = run(&plan, &config, &out).expect("build must run");

        let registry =
            std::fs::read_to_string(out.join("firstboot/tweaks.reg")).expect("tweaks.reg");
        assert!(registry.starts_with("Windows Registry Editor Version 5.00"));
        assert!(registry.contains(
            "[HKEY_LOCAL_MACHINE\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection]"
        ));
        assert!(registry.contains("\"AllowTelemetry\"=dword:00000000"));
        assert!(registry.contains("\"NtfsDisableLastAccessUpdate\"=dword:80000003"));
        assert!(
            !registry.contains("WinDefend"),
            "lean profile must never disable Defender"
        );
        assert!(
            !registry.contains("wuauserv"),
            "lean profile must never disable Windows Update"
        );
        assert!(out.join("firstboot/apply-firstboot.ps1").is_file());
        assert!(out.join("firstboot/apply-firstboot.cmd").is_file());
        assert!(out.join("firstboot/README-BUILD.txt").is_file());

        let deep =
            std::fs::read_to_string(out.join("firstboot/deep-removal.txt")).expect("deep file");
        assert!(deep.contains("appx.xbox\tT0"));

        let rust =
            std::fs::read_to_string(out.join("firstboot/rust-tools.txt")).expect("rust file");
        assert!(rust.contains("ripgrep\n"));
        let rust_ps1 = std::fs::read_to_string(out.join("firstboot/install-rust-tools.ps1"))
            .expect("install-rust-tools.ps1");
        assert!(rust_ps1.contains("BurntSushi.ripgrep.MSVC"));
        let firstboot = std::fs::read_to_string(out.join("firstboot/apply-firstboot.ps1"))
            .expect("apply-firstboot.ps1");
        assert!(firstboot.contains("install-rust-tools.ps1"));

        // The wizard leaves debloat empty, so that file is not written.
        assert!(!out.join("firstboot/debloat.txt").exists());
        assert!(!report.manifest.files.contains(&"firstboot/debloat.txt".to_string()));

        let manifest =
            std::fs::read_to_string(out.join("build-manifest.json")).expect("manifest file");
        let value: serde_json::Value = serde_json::from_str(&manifest).expect("manifest JSON");
        assert_eq!(value["profile"], "lean");
        assert_eq!(value["preset"], "safe");
        assert_eq!(value["image_kind"], "iso");
        assert_eq!(value["deep_tier"], "T0");
        assert!(value["steps"].as_array().unwrap().len() >= 7);
        assert!(report.manifest.files.contains(&"build-manifest.json".to_string()));
        assert!(report.manifest.steps.iter().any(|step| step.action == "probe-image"));

        let lines = report_lines(&report);
        assert_eq!(lines.first().map(String::as_str), Some("Steps:"));
        assert!(lines.iter().any(|line| line.contains("probe-image")), "{lines:?}");
        assert!(lines
            .iter()
            .any(|line| line.starts_with(&format!("Build folder: {}", out.display()))));
        assert!(lines
            .iter()
            .any(|line| line.contains("does not mount or change the image")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extreme_tweaks_reach_the_current_user_hive() {
        let dir = temp_dir("extreme");
        let iso = dir.join("win10.iso");
        std::fs::create_dir_all(&dir).unwrap();
        write_iso(&iso);
        let out = dir.join("out");

        let config = config();
        let plan = plan_for("performance", &iso);
        run(&plan, &config, &out).expect("build must run");

        let registry =
            std::fs::read_to_string(out.join("firstboot/tweaks.reg")).expect("tweaks.reg");
        assert!(registry.contains("[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows"));
        assert!(registry.contains("\"DisableAntiSpyware\"=dword:00000001"));
        assert!(
            registry.contains("\"SearchboxTaskbarMode\"=dword:00000000"),
            "extreme.json must override SearchboxTaskbarMode to 0: {registry}"
        );
        assert!(
            registry.contains("\"VisualFXSetting\"=dword:00000002"),
            "extreme.json must override VisualFXSetting to 2: {registry}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn debloat_items_are_written_and_listed_in_the_manifest() {
        let dir = temp_dir("debloat");
        let iso = dir.join("win10.iso");
        std::fs::create_dir_all(&dir).unwrap();
        write_iso(&iso);
        let out = dir.join("out");

        let config = config();
        let mut plan = plan_for("safe", &iso);
        plan.debloat = vec!["Microsoft.BingWeather".to_string(), "DiagTrack".to_string()];
        let report = run(&plan, &config, &out).expect("build must run");

        let debloat =
            std::fs::read_to_string(out.join("firstboot/debloat.txt")).expect("debloat file");
        assert_eq!(debloat, "Microsoft.BingWeather\nDiagTrack\n");
        assert!(report.manifest.files.contains(&"firstboot/debloat.txt".to_string()));
        let step = report
            .manifest
            .steps
            .iter()
            .find(|step| step.action == "debloat")
            .expect("debloat step");
        assert!(step.actual.contains("2 items in firstboot/debloat.txt"), "{}", step.actual);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_disabled_rust_profile_writes_no_tool_list() {
        let dir = temp_dir("norust");
        let iso = dir.join("win10.iso");
        std::fs::create_dir_all(&dir).unwrap();
        write_iso(&iso);
        let out = dir.join("out");

        let config = config();
        let plan = plan_with_rust("safe", &iso, Some("none"));
        let report = run(&plan, &config, &out).expect("build must run");

        assert!(!out.join("firstboot/rust-tools.txt").exists());
        assert_eq!(report.manifest.rust_tools, 0);
        let step = report
            .manifest
            .steps
            .iter()
            .find(|step| step.action == "rust-tools")
            .expect("rust-tools step");
        assert_eq!(step.actual, "skipped: no Rust tools in the plan");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_tweaks_are_written_once() {
        let dir = temp_dir("dup");
        let iso = dir.join("win10.iso");
        std::fs::create_dir_all(&dir).unwrap();
        write_iso(&iso);
        let config = config();
        let plan = plan_for("safe", &iso);
        let before = run(&plan, &config, &dir.join("before")).expect("build must run");

        let mut duplicated = plan_for("safe", &iso);
        duplicated.tweaks.push("AllowTelemetry".to_string());
        let after = run(&duplicated, &config, &dir.join("after")).expect("build must run");

        let registry =
            std::fs::read_to_string(dir.join("after/firstboot/tweaks.reg")).expect("tweaks.reg");
        assert_eq!(registry.matches("\"AllowTelemetry\"=").count(), 1);
        let actual = |report: &BuildReport| {
            report
                .manifest
                .steps
                .iter()
                .find(|step| step.action == "registry-tweaks")
                .expect("registry step")
                .actual
                .clone()
        };
        assert_eq!(actual(&before), actual(&after), "a duplicate tweak adds no write");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unwritable_build_folder_fails_with_a_write_error() {
        let dir = temp_dir("writefail");
        let iso = dir.join("win10.iso");
        std::fs::create_dir_all(&dir).unwrap();
        write_iso(&iso);
        // A file where the build folder should go makes `create_dir_all` fail.
        let out = dir.join("out");
        std::fs::write(&out, "not a folder").unwrap();

        let config = config();
        let plan = plan_for("safe", &iso);
        let error = run(&plan, &config, &out).expect_err("a file blocks the build folder");

        assert!(matches!(error, BuildError::Write { .. }), "{error}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_image_leaves_no_build_folder() {
        let dir = temp_dir("missing");
        let iso = dir.join("no-such.iso");
        let out = dir.join("out");

        let config = config();
        let plan = plan_for("safe", &iso);
        let error = run(&plan, &config, &out).expect_err("a missing image must fail");

        assert!(matches!(error, BuildError::Image(_)));
        assert!(!out.exists(), "no build folder without an image");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_image_is_never_changed() {
        let dir = temp_dir("unchanged");
        let iso = dir.join("win10.iso");
        std::fs::create_dir_all(&dir).unwrap();
        write_iso(&iso);
        let before = std::fs::read(&iso).unwrap();

        let config = config();
        let plan = plan_for("safe", &iso);
        run(&plan, &config, &dir.join("out")).expect("build must run");

        let after = std::fs::read(&iso).unwrap();
        assert_eq!(before, after, "the source image must stay byte for byte the same");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
