//! WinRust integration model.
//!
//! This model never holds an invented hash. A real SHA-256 comes from the
//! release manifest or from `config/rust-tools.json`. When no hash is known,
//! the check reports `NotChecked` and the caller must say so, instead of
//! printing a false pass.

/// WinRust tool entry point expectation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinRustTool {
    pub name: String,
    pub path: String,
    /// SHA-256 of the release asset, as 64 hex characters.
    /// `None` means the value is not known yet.
    pub expected_sha256: Option<String>,
}

/// Result of a hash check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashCheck {
    /// The hash is known and the file matches it.
    Match,
    /// The hash is known and the file does not match it.
    Mismatch,
    /// No usable hash is known, so nothing was checked.
    NotChecked,
}

impl WinRustTool {
    /// Where the tool is expected to be, with no hash until the manifest
    /// supplies one.
    pub fn default_expectations() -> Vec<WinRustTool> {
        vec![WinRustTool {
            name: "WinRust".to_string(),
            path: "tools/bin/winrust/WinRust.exe".to_string(),
            expected_sha256: None,
        }]
    }

    /// Build an entry with a hash that came from data, not from this crate.
    pub fn with_hash(name: &str, path: &str, sha256: impl Into<String>) -> Self {
        Self {
            name: name.to_string(),
            path: path.to_string(),
            expected_sha256: Some(sha256.into()),
        }
    }

    /// Check a computed hash against the expected one.
    ///
    /// A missing or malformed expectation gives `NotChecked`. It never gives
    /// `Match`, so a wrong value cannot pass by accident.
    pub fn check(&self, actual_sha256: &str) -> HashCheck {
        let Some(expected) = self.expected_sha256.as_deref() else {
            return HashCheck::NotChecked;
        };

        if !is_sha256_hex(expected) {
            return HashCheck::NotChecked;
        }

        if expected.eq_ignore_ascii_case(actual_sha256.trim()) {
            HashCheck::Match
        } else {
            HashCheck::Mismatch
        }
    }
}

use std::io::Read;
use std::path::Path;

use crate::config::{ConfigSet, RustTool};
use crate::plan::Plan;

/// The Rust tool catalog as text lines, with the WinRust check entry.
pub fn catalog_lines(config: &ConfigSet) -> Vec<String> {
    let mut lines = vec![format!("Rust tools ({}):", config.rust_tools.len())];
    for tool in &config.rust_tools {
        lines.push(format!(
            "  {:<18}{:<8}{:<8}{}",
            tool.id, tool.category, tool.risk, tool.name
        ));
    }
    let expected = winrust_expectation(config);
    let hash = expected.expected_sha256.as_deref().unwrap_or("not set");
    lines.push(format!(
        "  {} expected at {}, SHA-256 {}",
        expected.name, expected.path, hash
    ));
    lines.push(
        "Note: this lists the tools. Use `rust <plan.json> --install` to install a plan's tools."
            .to_string(),
    );
    lines
}

/// The Rust tools a plan names, as text lines.
pub fn plan_lines(plan: &Plan, config: &ConfigSet) -> Vec<String> {
    if !plan.rust.enabled || plan.rust.tools.is_empty() {
        return vec!["rust: disabled; the plan names no Rust tools".to_string()];
    }

    let mut lines = vec![format!("rust tools ({}):", plan.rust.tools.len())];
    for id in &plan.rust.tools {
        match config.rust_tools.iter().find(|tool| &tool.id == id) {
            Some(tool) => lines.push(format!(
                "  {:<18}{:<8}{:<8}{}",
                tool.id, tool.category, tool.risk, tool.name
            )),
            None => lines.push(format!("  {id}: not in the config tree")),
        }
    }
    lines
}

/// One way to install a planned tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStep {
    /// Run an installer program with these arguments.
    Run { program: String, args: Vec<String> },
    /// No automatic download: the user downloads the release asset by hand.
    Manual {
        repo: String,
        asset: String,
        folder: String,
    },
}

impl InstallStep {
    /// One line that says what will be done.
    pub fn describe(&self) -> String {
        match self {
            InstallStep::Run { program, args } => {
                format!("run `{program} {}`", args.join(" "))
            }
            InstallStep::Manual {
                repo,
                asset,
                folder,
            } => format!(
                "manual step: download the release asset matching `{asset}` from {repo} and stage it in {folder}"
            ),
        }
    }
}

/// A planned tool and how to install it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolInstall {
    pub id: String,
    pub name: String,
    pub step: InstallStep,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("Rust tool not in the config tree: {0}")]
    UnknownTool(String),

    #[error("tool {id} has no supported installer: {installer}")]
    UnsupportedInstaller { id: String, installer: String },

    #[error("tool {id} has installer {installer} but no package name in the config")]
    MissingPackage { id: String, installer: String },
}

fn step_for(tool: &RustTool, install_root: &str) -> Result<InstallStep, InstallError> {
    match tool.install.as_str() {
        "winget" => {
            if tool.winget.is_empty() {
                return Err(InstallError::MissingPackage {
                    id: tool.id.clone(),
                    installer: "winget".to_string(),
                });
            }
            Ok(InstallStep::Run {
                program: "winget".to_string(),
                args: vec![
                    "install".to_string(),
                    "--id".to_string(),
                    tool.winget.clone(),
                    "-e".to_string(),
                    "--silent".to_string(),
                ],
            })
        }
        "cargo" => {
            if tool.crate_name.is_empty() {
                return Err(InstallError::MissingPackage {
                    id: tool.id.clone(),
                    installer: "cargo".to_string(),
                });
            }
            Ok(InstallStep::Run {
                program: "cargo".to_string(),
                args: vec!["install".to_string(), tool.crate_name.clone()],
            })
        }
        "github" => Ok(InstallStep::Manual {
            repo: tool.repo.clone(),
            asset: tool.asset.clone(),
            folder: install_root.to_string(),
        }),
        other => Err(InstallError::UnsupportedInstaller {
            id: tool.id.clone(),
            installer: other.to_string(),
        }),
    }
}

/// The install steps for the tools a plan names, in plan order.
pub fn install_steps(plan: &Plan, config: &ConfigSet) -> Result<Vec<ToolInstall>, InstallError> {
    let mut steps = Vec::new();
    if !plan.rust.enabled {
        return Ok(steps);
    }

    for id in &plan.rust.tools {
        let Some(tool) = config.rust_tools.iter().find(|tool| &tool.id == id) else {
            return Err(InstallError::UnknownTool(id.clone()));
        };
        steps.push(ToolInstall {
            id: tool.id.clone(),
            name: tool.name.clone(),
            step: step_for(tool, &config.rust_install_root)?,
        });
    }
    Ok(steps)
}

/// Preview lines for the install steps. This runs nothing.
pub fn install_lines(steps: &[ToolInstall]) -> Vec<String> {
    if steps.is_empty() {
        return vec!["install steps: none; the plan names no Rust tools".to_string()];
    }

    let mut lines = vec![format!("install steps ({}):", steps.len())];
    for install in steps {
        lines.push(format!("  {}: {}", install.id, install.step.describe()));
    }
    lines
}

/// The WinRust entry from the config. The path comes from the core
/// expectation; the hash comes from `sha256` in the config when present.
pub fn winrust_expectation(config: &ConfigSet) -> WinRustTool {
    let path = WinRustTool::default_expectations()
        .into_iter()
        .next()
        .map(|tool| tool.path)
        .unwrap_or_default();

    match config.rust_tools.iter().find(|tool| tool.id == "winrust") {
        Some(tool) if !tool.sha256.is_empty() => {
            WinRustTool::with_hash("WinRust", &path, tool.sha256.clone())
        }
        _ => WinRustTool {
            name: "WinRust".to_string(),
            path,
            expected_sha256: None,
        },
    }
}

/// Check a local file against the WinRust hash in the config.
///
/// Returns `NotChecked` when the config holds no usable SHA-256, so the
/// caller can say so instead of claiming a match.
pub fn check_winrust(config: &ConfigSet, file: &Path) -> Result<HashCheck, std::io::Error> {
    let expected = winrust_expectation(config);
    let usable = expected
        .expected_sha256
        .as_deref()
        .is_some_and(is_sha256_hex);
    if !usable {
        return Ok(HashCheck::NotChecked);
    }

    let actual = sha256_file(file)?;
    Ok(expected.check(&actual))
}

/// Incremental SHA-256 over a byte stream (constant memory usage).
pub fn sha256_reader(mut reader: impl Read) -> std::io::Result<String> {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let compress = |h: &mut [u32; 8], chunk: &[u8; 64]| {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = *h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);

            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for (slot, value) in h.iter_mut().zip(v) {
            *slot = slot.wrapping_add(value);
        }
    };

    let mut buf = [0u8; 65536];
    let mut block = [0u8; 64];
    let mut block_len = 0usize;
    let mut total_bytes = 0u64;

    loop {
        let read = reader.read(&mut buf)?;
        if read == 0 {
            break;
        }
        total_bytes = total_bytes.wrapping_add(read as u64);
        let mut slice = &buf[..read];
        if block_len > 0 {
            let need = (64 - block_len).min(slice.len());
            block[block_len..block_len + need].copy_from_slice(&slice[..need]);
            block_len += need;
            slice = &slice[need..];
            if block_len == 64 {
                compress(&mut h, &block);
                block_len = 0;
            }
        }
        while slice.len() >= 64 {
            let chunk: &[u8; 64] = slice[..64].try_into().expect("64 bytes");
            compress(&mut h, chunk);
            slice = &slice[64..];
        }
        if !slice.is_empty() {
            block[..slice.len()].copy_from_slice(slice);
            block_len = slice.len();
        }
    }

    let bit_len = total_bytes.wrapping_mul(8);
    block[block_len] = 0x80;
    block_len += 1;
    if block_len > 56 {
        block[block_len..64].fill(0);
        compress(&mut h, &block);
        block_len = 0;
    }
    block[block_len..56].fill(0);
    block[56..64].copy_from_slice(&bit_len.to_be_bytes());
    compress(&mut h, &block);

    Ok(h.iter().map(|word| format!("{word:08x}")).collect())
}

/// SHA-256 of a byte slice, as 64 lower-case hex characters.
pub fn sha256_hex(bytes: &[u8]) -> String {
    sha256_reader(std::io::Cursor::new(bytes)).expect("in-memory read never fails")
}

/// SHA-256 of a file, streamed in 64 KiB chunks.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    sha256_reader(std::io::BufReader::new(file))
}

/// True for 64 hex characters, in either case.
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_LOOKING: &str = "9f2c4b1e7a6d0358c1a4f0e9b7d2536c8ae0417f3b9d6c2e5a8f7b4d1c0e396a";

    #[test]
    fn the_default_entry_has_no_invented_hash() {
        for tool in WinRustTool::default_expectations() {
            assert_eq!(tool.expected_sha256, None, "no hash may be hard-coded");
        }
    }

    #[test]
    fn a_known_hash_matches_in_either_case() {
        let tool = WinRustTool::with_hash("WinRust", "WinRust.exe", REAL_LOOKING.to_uppercase());

        assert_eq!(tool.check(REAL_LOOKING), HashCheck::Match);
        assert_eq!(tool.check(&REAL_LOOKING.to_uppercase()), HashCheck::Match);
    }

    #[test]
    fn a_wrong_hash_is_a_mismatch() {
        let tool = WinRustTool::with_hash("WinRust", "WinRust.exe", REAL_LOOKING);

        assert_eq!(tool.check(&"0".repeat(64)), HashCheck::Mismatch);
    }

    #[test]
    fn a_missing_hash_is_not_checked() {
        let tool = WinRustTool::default_expectations().remove(0);

        assert_eq!(tool.check(REAL_LOOKING), HashCheck::NotChecked);
    }

    #[test]
    fn a_malformed_hash_is_not_checked() {
        let tool = WinRustTool::with_hash("WinRust", "WinRust.exe", "placeholder");

        assert_eq!(tool.check(REAL_LOOKING), HashCheck::NotChecked);
    }

    #[test]
    fn the_catalog_lines_list_tools_and_winrust() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        let config = crate::config::ConfigRoot::new(path)
            .load()
            .expect("the repo tree must load");

        let text = catalog_lines(&config).join("\n");
        assert!(text.contains("Rust tools ("), "{text}");
        assert!(text.contains("winrust"), "{text}");
        assert!(text.contains("SHA-256 not set"), "{text}");
    }

    #[test]
    fn the_plan_lines_list_the_planned_tools() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        let config = crate::config::ConfigRoot::new(path)
            .load()
            .expect("the repo tree must load");
        let choices = crate::wizard::WizardChoices {
            kind: "iso".to_string(),
            path: "G:/iso/win10.iso".to_string(),
            preset: "safe".to_string(),
            ..Default::default()
        };
        let plan = crate::wizard::build_plan(&choices, &config).expect("safe must build");

        let text = plan_lines(&plan, &config).join("\n");
        assert!(text.contains("rust tools ("), "{text}");
        assert!(text.contains("ripgrep"), "{text}");

        let off = crate::wizard::build_plan(
            &crate::wizard::WizardChoices {
                rust: Some("none".to_string()),
                ..choices
            },
            &config,
        )
        .expect("safe must build");
        let text = plan_lines(&off, &config).join("\n");
        assert!(text.contains("rust: disabled"), "{text}");
    }

    #[test]
    fn only_64_hex_characters_are_accepted() {
        assert!(is_sha256_hex(REAL_LOOKING));
        assert!(!is_sha256_hex(&REAL_LOOKING[..63]));
        assert!(!is_sha256_hex("zzzz"));
        assert!(!is_sha256_hex(""));
    }

    fn repo_config() -> ConfigSet {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
        crate::config::ConfigRoot::new(path)
            .load()
            .expect("the repo tree must load")
    }

    fn plan_with_tools(config: &ConfigSet, tools: &[&str], enabled: bool) -> Plan {
        let choices = crate::wizard::WizardChoices {
            kind: "iso".to_string(),
            path: "G:/iso/win10.iso".to_string(),
            preset: "safe".to_string(),
            ..Default::default()
        };
        let mut plan = crate::wizard::build_plan(&choices, config).expect("safe must build");
        plan.rust.enabled = enabled;
        plan.rust.tools = tools.iter().map(|id| id.to_string()).collect();
        plan
    }

    #[test]
    fn sha256_matches_the_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn install_steps_follow_the_configured_installer() {
        let config = repo_config();
        let plan = plan_with_tools(&config, &["ripgrep", "bottom", "winrust"], true);

        let steps = install_steps(&plan, &config).expect("steps");
        assert_eq!(steps.len(), 3);
        assert_eq!(
            steps[0].step,
            InstallStep::Run {
                program: "winget".to_string(),
                args: vec![
                    "install".to_string(),
                    "--id".to_string(),
                    "BurntSushi.ripgrep.MSVC".to_string(),
                    "-e".to_string(),
                    "--silent".to_string(),
                ],
            }
        );
        assert_eq!(
            steps[1].step,
            InstallStep::Run {
                program: "cargo".to_string(),
                args: vec!["install".to_string(), "bottom".to_string()],
            }
        );
        match &steps[2].step {
            InstallStep::Manual {
                repo, asset, folder,
            } => {
                assert_eq!(repo, "Lemxy/WinRust");
                assert!(asset.contains("winrust"), "{asset}");
                assert_eq!(folder, "C:\\Tools\\Rust");
            }
            other => panic!("winrust must be a manual step: {other:?}"),
        }

        let text = install_lines(&steps).join("\n");
        assert!(
            text.contains("run `winget install --id BurntSushi.ripgrep.MSVC -e --silent`"),
            "{text}"
        );
        assert!(text.contains("manual step:"), "{text}");
    }

    #[test]
    fn a_disabled_plan_has_no_install_steps() {
        let config = repo_config();
        let plan = plan_with_tools(&config, &[], false);

        let steps = install_steps(&plan, &config).expect("steps");
        assert!(steps.is_empty());
        assert!(install_lines(&steps)[0].contains("none"));
    }

    #[test]
    fn bad_installer_data_is_refused() {
        let config = repo_config();
        let plan = plan_with_tools(&config, &["ripgrep"], true);

        let mut bad = config.clone();
        bad.rust_tools
            .iter_mut()
            .find(|tool| tool.id == "ripgrep")
            .unwrap()
            .winget
            .clear();
        assert!(matches!(
            install_steps(&plan, &bad),
            Err(InstallError::MissingPackage { .. })
        ));

        let mut bad = config.clone();
        bad.rust_tools
            .iter_mut()
            .find(|tool| tool.id == "ripgrep")
            .unwrap()
            .install = "msi".to_string();
        assert!(matches!(
            install_steps(&plan, &bad),
            Err(InstallError::UnsupportedInstaller { .. })
        ));

        let plan = plan_with_tools(&config, &["not-a-tool"], true);
        assert!(matches!(
            install_steps(&plan, &config),
            Err(InstallError::UnknownTool(_))
        ));
    }

    #[test]
    fn winrust_hash_is_checked_only_when_the_config_has_one() {
        let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let file = std::env::temp_dir().join("hybridkit-winrust-hash-test.bin");
        std::fs::write(&file, b"abc").unwrap();

        let config = repo_config();
        assert_eq!(
            check_winrust(&config, &file).expect("no hash must not fail"),
            HashCheck::NotChecked
        );
        assert_eq!(winrust_expectation(&config).expected_sha256, None);

        let mut with_hash = config.clone();
        with_hash
            .rust_tools
            .iter_mut()
            .find(|tool| tool.id == "winrust")
            .unwrap()
            .sha256 = known.to_string();
        assert_eq!(winrust_expectation(&with_hash).expected_sha256.as_deref(), Some(known));
        assert_eq!(
            check_winrust(&with_hash, &file).expect("check must run"),
            HashCheck::Match
        );

        std::fs::write(&file, b"abcd").unwrap();
        assert_eq!(
            check_winrust(&with_hash, &file).expect("check must run"),
            HashCheck::Mismatch
        );

        let mut bad_hash = with_hash.clone();
        bad_hash
            .rust_tools
            .iter_mut()
            .find(|tool| tool.id == "winrust")
            .unwrap()
            .sha256 = "placeholder".to_string();
        assert_eq!(
            check_winrust(&bad_hash, &file).expect("bad hash must not fail"),
            HashCheck::NotChecked
        );

        let _ = std::fs::remove_file(file);
    }
}
