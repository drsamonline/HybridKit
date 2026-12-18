//! Environment & toolchain diagnostics (`hybridkit-cli doctor` and GUI).

use std::path::PathBuf;
use std::process::Command;

use crate::config::ConfigSet;

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

impl Diagnostic {
    pub fn line(&self) -> String {
        let status = if self.ok { "ok  " } else { "WARN" };
        format!("{status} {}: {}", self.name, self.detail)
    }
}

fn has_program(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next().unwrap_or("").trim().to_string();
    if output.status.success() || !line.is_empty() {
        Some(if line.is_empty() {
            "available".to_string()
        } else {
            line
        })
    } else {
        None
    }
}

/// Probe host readiness: config tree, DISM binary, MSVC/Windows SDK, and package tools.
pub fn run(config: Option<&ConfigSet>) -> Vec<Diagnostic> {
    let mut items = Vec::new();

    match config {
        Some(set) => items.push(Diagnostic {
            name: "config",
            ok: true,
            detail: format!(
                "{} ({} presets, {} Rust tools, {} checklist items)",
                set.root.display(),
                set.presets.len(),
                set.rust_tools.len(),
                set.checklist_items.len()
            ),
        }),
        None => items.push(Diagnostic {
            name: "config",
            ok: false,
            detail: "config folder not loaded; set HYBRIDKIT_CONFIG".to_string(),
        }),
    }

    let dism = hybridkit_dism::host_status();
    items.push(Diagnostic {
        name: "dism",
        ok: dism.available,
        detail: dism
            .dism_path
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "dism.exe not found in System32".to_string()),
    });

    let msvc_dir = std::env::var_os("VCToolsInstallDir")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            let p = PathBuf::from(r"C:\BuildTools\VC\Tools\MSVC\14.52.37025");
            p.is_dir().then_some(p)
        });
    items.push(Diagnostic {
        name: "msvc",
        ok: msvc_dir.is_some(),
        detail: msvc_dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "global MSVC toolchain not detected".to_string()),
    });

    let sdk_dir = std::env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .filter(|p| p.join("Lib").is_dir())
        .or_else(|| {
            let p = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10");
            p.join("Lib").join("10.0.28000.0").join("um").is_dir().then_some(p)
        });
    items.push(Diagnostic {
        name: "windows sdk",
        ok: sdk_dir.is_some(),
        detail: sdk_dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Windows 10 SDK um libs not detected".to_string()),
    });

    for (name, program, args) in [
        ("cargo", "cargo", &["--version"][..]),
        ("rustc", "rustc", &["--version"][..]),
        ("winget", "winget", &["--version"][..]),
    ] {
        let found = has_program(program, args);
        items.push(Diagnostic {
            name,
            ok: found.is_some(),
            detail: found.unwrap_or_else(|| format!("{program} not on PATH")),
        });
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_returns_expected_sections() {
        let items = run(None);
        assert!(items.iter().any(|d| d.name == "config" && !d.ok));
        assert!(items.iter().any(|d| d.name == "dism"));
        assert!(items.iter().any(|d| d.name == "msvc"));
        assert!(items.iter().any(|d| d.name == "windows sdk"));
    }
}
