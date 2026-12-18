//! Boot-media catalog and verification model.
//!
//! The catalog data lives in `config/boot-media.json`, not in this crate.
//! This module only gives typed access to it, so the two copies cannot drift.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::config::{BootExtraEntry, ConfigSet};
use crate::plan::Plan;

/// Every boot extra in the loaded config.
pub fn extras(set: &ConfigSet) -> &[BootExtraEntry] {
    &set.boot_extras
}

/// Find one boot extra by id, for example `win10pe`.
pub fn find<'a>(set: &'a ConfigSet, id: &str) -> Option<&'a BootExtraEntry> {
    set.boot_extras.iter().find(|extra| extra.id == id)
}

/// The boot extra catalog as text lines.
pub fn catalog_lines(set: &ConfigSet) -> Vec<String> {
    let mut lines = vec![format!("boot extras ({}):", set.boot_extras.len())];
    for extra in extras(set) {
        lines.push(format!(
            "  {:<10}{:<14}{:>5} MB  {:<12}{}",
            extra.id, extra.kind, extra.size_mb, extra.source, extra.name
        ));
    }
    lines
}

/// Find a supplied file for a boot extra in `folder`: the catalog file name
/// first, then `<id>.iso`.
pub fn local_file(set: &ConfigSet, id: &str, folder: &Path) -> Option<PathBuf> {
    let extra = find(set, id)?;
    let fallback = format!("{id}.iso");
    for name in [extra.file.as_str(), fallback.as_str()] {
        if name.is_empty() {
            continue;
        }
        let path = folder.join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// Report on the boot extras a plan names, and whether each file is present
/// in `folder`. Does not copy or download anything.
pub fn plan_lines(plan: &Plan, set: &ConfigSet, folder: &Path) -> Vec<String> {
    let chosen = plan
        .boot_media
        .as_ref()
        .map(|boot| boot.extras.as_slice())
        .unwrap_or(&[]);

    if chosen.is_empty() {
        return vec!["boot extras: none in the plan".to_string()];
    }

    let mut lines = vec![format!("boot extras ({}):", chosen.len())];
    for id in chosen {
        match find(set, id) {
            Some(extra) => {
                lines.push(format!(
                    "  {}: {} ({}, {} MB, source {})",
                    extra.id, extra.name, extra.kind, extra.size_mb, extra.source
                ));
                if !extra.url.is_empty() {
                    lines.push(format!("    url: {}", extra.url));
                }
                if !extra.note.is_empty() {
                    lines.push(format!("    note: {}", extra.note));
                }
                match local_file(set, id, folder) {
                    Some(path) => lines.push(format!("    file: found at {}", path.display())),
                    None => lines.push(format!(
                        "    file: not found in {}; supply it there",
                        folder.display()
                    )),
                }
            }
            None => lines.push(format!("  {id}: not in the config tree")),
        }
    }
    lines.push(
        "Note: this command checks the boot media list. It does not copy, download or change any file."
            .to_string(),
    );
    lines
}

/// Incremental SHA-1 over a reader (used to verify boot-media ISOs against
/// `config/boot-media.json` metadata).
pub fn sha1_reader(mut reader: impl Read) -> std::io::Result<String> {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let compress = |h: &mut [u32; 5], chunk: &[u8; 64]| {
        let mut w = [0u32; 80];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = *h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    };

    let mut buf = [0u8; 65536];
    let mut block = [0u8; 64];
    let mut block_len = 0usize;
    let mut total = 0u64;
    loop {
        let read = reader.read(&mut buf)?;
        if read == 0 {
            break;
        }
        total = total.wrapping_add(read as u64);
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

    let bit_len = total.wrapping_mul(8);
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

/// Verify present boot-media files in `folder` against expected byte sizes and SHA-1.
pub fn verify_lines(plan: &Plan, set: &ConfigSet, folder: &Path) -> Vec<String> {
    let chosen = plan
        .boot_media
        .as_ref()
        .map(|boot| boot.extras.as_slice())
        .unwrap_or(&[]);
    if chosen.is_empty() {
        return vec!["boot extras verify: none in the plan".to_string()];
    }

    let mut lines = vec![format!("boot extras verification in {}:", folder.display())];
    for id in chosen {
        let Some(extra) = find(set, id) else {
            lines.push(format!("  {id}: not in the config tree"));
            continue;
        };
        let Some(path) = local_file(set, id, folder) else {
            lines.push(format!("  {id}: missing in {}", folder.display()));
            continue;
        };
        let size_ok = match (extra.bytes, std::fs::metadata(&path)) {
            (Some(expected), Ok(meta)) => {
                if meta.len() == expected {
                    "size ok".to_string()
                } else {
                    format!("size MISMATCH (got {}, expected {expected})", meta.len())
                }
            }
            (None, _) => "size not checked".to_string(),
            (_, Err(e)) => format!("size error: {e}"),
        };
        let hash_ok = if extra.sha1.is_empty() {
            "sha1 not set".to_string()
        } else {
            match std::fs::File::open(&path).and_then(|f| sha1_reader(std::io::BufReader::new(f))) {
                Ok(actual) if actual.eq_ignore_ascii_case(&extra.sha1) => "sha1 match".to_string(),
                Ok(actual) => format!("sha1 MISMATCH (got {actual}, expected {})", extra.sha1),
                Err(e) => format!("sha1 error: {e}"),
            }
        };
        lines.push(format!("  {id} ({}): {size_ok}, {hash_ok}", path.display()));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConfigRoot;
    use std::path::Path;

    fn repo_set() -> ConfigSet {
        let root = ConfigRoot::new(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config"),
        );
        root.load().expect("the repo config must load")
    }

    #[test]
    fn reads_the_three_boot_extras_from_config() {
        let set = repo_set();

        assert_eq!(extras(&set).len(), 3);
        let win10pe = find(&set, "win10pe").expect("win10pe must be in the catalog");
        assert_eq!(win10pe.kind, "pe-iso");
        assert!(win10pe.size_mb > 0, "the size must come from the file");
    }

    #[test]
    fn an_unknown_id_is_not_found() {
        let set = repo_set();

        assert!(find(&set, "not-an-extra").is_none());
    }

    #[test]
    fn the_catalog_lines_list_the_extras() {
        let set = repo_set();

        let text = catalog_lines(&set).join("\n");
        assert!(text.contains("boot extras (3)"), "{text}");
        assert!(text.contains("win10pe"), "{text}");
        assert!(text.contains("win7pe"), "{text}");
    }

    #[test]
    fn plan_lines_report_a_supplied_file() {
        let set = repo_set();
        let folder = std::env::temp_dir().join("hybridkit-core-bootmedia");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let iso = folder.join("WPE64.iso");
        std::fs::write(&iso, b"x").unwrap();

        let plan = Plan {
            version: set.schema_version.clone(),
            preset: None,
            profile: "lean".to_string(),
            image: crate::plan::ImagePlan {
                path: "G:/iso/win10.iso".to_string(),
                index: None,
                kind: "iso".to_string(),
                target_os: "auto".to_string(),
            },
            tweaks: Vec::new(),
            debloat: Vec::new(),
            deep: crate::plan::DeepPlan {
                tier: crate::plan::DeepTier::T0,
                items: Vec::new(),
            },
            rust: crate::plan::RustPlan {
                enabled: false,
                tools: Vec::new(),
            },
            boot_media: Some(crate::plan::BootMediaPlan {
                extras: vec!["win10pe".to_string(), "puppy".to_string()],
            }),
            multiboot: None,
            keep_tags: None,
            reset_base: false,
        };

        let text = plan_lines(&plan, &set, &folder).join("\n");
        assert!(text.contains("boot extras (2)"), "{text}");
        assert!(text.contains(&format!("file: found at {}", iso.display())), "{text}");
        assert!(text.contains("file: not found in"), "{text}");
        assert!(text.contains("does not copy, download or change"), "{text}");

        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn plan_lines_say_when_the_plan_names_no_extras() {
        let set = repo_set();
        let plan = Plan {
            version: set.schema_version.clone(),
            preset: None,
            profile: "lean".to_string(),
            image: crate::plan::ImagePlan {
                path: "G:/iso/win10.iso".to_string(),
                index: None,
                kind: "iso".to_string(),
                target_os: "auto".to_string(),
            },
            tweaks: Vec::new(),
            debloat: Vec::new(),
            deep: crate::plan::DeepPlan {
                tier: crate::plan::DeepTier::T0,
                items: Vec::new(),
            },
            rust: crate::plan::RustPlan {
                enabled: false,
                tools: Vec::new(),
            },
            boot_media: None,
            multiboot: None,
            keep_tags: None,
            reset_base: false,
        };

        let text = plan_lines(&plan, &set, Path::new("bootmedia")).join("\n");
        assert!(text.contains("none in the plan"), "{text}");
    }

    #[test]
    fn sha1_matches_known_vector_and_verifies_files() {
        let hash = sha1_reader(std::io::Cursor::new(b"abc")).expect("sha1");
        assert_eq!(hash, "a9993e364706816aba3e25717850c26c9cd0d89d");

        let set = repo_set();
        let folder = std::env::temp_dir().join("hybridkit-core-bootmedia-verify");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("WPE64.iso"), b"wrong").unwrap();

        let plan = Plan {
            version: set.schema_version.clone(),
            preset: None,
            profile: "lean".to_string(),
            image: crate::plan::ImagePlan {
                path: "G:/iso/win10.iso".to_string(),
                index: None,
                kind: "iso".to_string(),
                target_os: "auto".to_string(),
            },
            tweaks: Vec::new(),
            debloat: Vec::new(),
            deep: crate::plan::DeepPlan {
                tier: crate::plan::DeepTier::T0,
                items: Vec::new(),
            },
            rust: crate::plan::RustPlan {
                enabled: false,
                tools: Vec::new(),
            },
            boot_media: Some(crate::plan::BootMediaPlan {
                extras: vec!["win10pe".to_string()],
            }),
            multiboot: None,
            keep_tags: None,
            reset_base: false,
        };

        let text = verify_lines(&plan, &set, &folder).join("\n");
        assert!(text.contains("size MISMATCH"), "{text}");
        assert!(text.contains("sha1 MISMATCH"), "{text}");

        let _ = std::fs::remove_dir_all(&folder);
    }
}
