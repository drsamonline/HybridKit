//! Image probe for ISO, WIM and ESD files.
//!
//! The probe reads the file signature and a few fixed fields. For WIM and ESD
//! it also asks `hybridkit-dism` for the image list, so it can show the
//! editions. It does not mount the image and does not change it. The CLI and the GUI both use
//! this module, so they report the same facts.
//!
//! Deep image work belongs to `hybridkit-dism`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Offset of the ISO 9660 volume descriptor signature `CD001`.
const ISO_SIGNATURE_OFFSET: u64 = 0x8000 + 1;
/// Offset of the ISO 9660 volume identifier.
const ISO_VOLUME_LABEL_OFFSET: u64 = 0x8000 + 0x28;
const ISO_VOLUME_LABEL_LEN: usize = 32;
const ISO_SIGNATURE: &[u8; 5] = b"CD001";

/// Magic at the start of a WIM or ESD file.
const WIM_MAGIC: &[u8; 8] = b"MSWIM\0\0\0";
/// Offset of the WIM header size (`cbSize`).
const WIM_HEADER_SIZE_OFFSET: u64 = 8;
/// Offset of the WIM format version (`dwVersion`).
const WIM_VERSION_OFFSET: u64 = 12;
/// Offset of the image count (`dwImageCount`).
const WIM_IMAGE_COUNT_OFFSET: u64 = 0x2C;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Iso,
    Wim,
    Esd,
}

impl ImageKind {
    pub fn label(self) -> &'static str {
        match self {
            ImageKind::Iso => "ISO 9660 image",
            ImageKind::Wim => "WIM image",
            ImageKind::Esd => "ESD image",
        }
    }
}

/// One image (edition) inside a WIM or ESD.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edition {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub edition_id: String,
    pub total_bytes: Option<u64>,
    pub display_name: String,
    pub arch: Option<String>,
    pub version: Option<String>,
    pub languages: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImageInfo {
    pub path: PathBuf,
    pub kind: ImageKind,
    pub size_bytes: u64,
    /// ISO 9660 volume identifier, when the file is an ISO.
    pub volume_label: Option<String>,
    /// WIM header size in bytes, when the file is a WIM or ESD.
    pub wim_header_size: Option<u32>,
    /// WIM format version (for example `0x00010d00`).
    pub wim_version: Option<u32>,
    /// Number of images the WIM header claims.
    pub wim_image_count: Option<u32>,
    /// Editions read from the WIM XML metadata.
    pub editions: Vec<Edition>,
    /// Set when the file is a WIM or ESD but its editions could not be read.
    pub editions_error: Option<String>,
}

impl ImageInfo {
    /// Report lines for display. The CLI prints them; the GUI shows them.
    pub fn summary(&self) -> Vec<String> {
        let mut lines = vec![
            format!("{}: info on {}", crate::tool_name(), self.path.display()),
            format!("  kind: {}", self.kind.label()),
            format!("  size: {}", format_size(self.size_bytes)),
        ];

        if let Some(label) = &self.volume_label {
            lines.push(format!("  volume label: {label}"));
        }
        if let Some(size) = self.wim_header_size {
            lines.push(format!("  WIM header size: {size} bytes"));
        }
        if let Some(version) = self.wim_version {
            lines.push(format!("  WIM format version: 0x{version:08x}"));
        }
        if let Some(count) = self.wim_image_count {
            lines.push(format!("  images in header: {count}"));
        }

        if let Some(error) = &self.editions_error {
            lines.push(format!("  editions: cannot read ({error})"));
        } else if !self.editions.is_empty() {
            lines.push(format!("  editions: {}", self.editions.len()));
            for edition in &self.editions {
                lines.extend(edition_lines(edition));
            }
        }

        lines
    }
}

fn edition_lines(edition: &Edition) -> Vec<String> {
    let mut lines = vec![format!("    edition {}: {}", edition.index, edition.name)];

    if !edition.display_name.is_empty() && edition.display_name != edition.name {
        lines.push(format!("      display name: {}", edition.display_name));
    }
    if !edition.edition_id.is_empty() {
        lines.push(format!("      edition ID: {}", edition.edition_id));
    }
    if let Some(arch) = &edition.arch {
        lines.push(format!("      arch: {arch}"));
    }
    if let Some(version) = &edition.version {
        lines.push(format!("      version: {version}"));
    }
    if !edition.languages.is_empty() {
        lines.push(format!("      languages: {}", edition.languages.join(", ")));
    }
    if let Some(os) = edition.os_family() {
        lines.push(format!(
            "      target OS: {}",
            if os == "win11" { "Windows 11" } else { "Windows 10" }
        ));
    }
    if !edition.description.is_empty() && edition.description != edition.name {
        lines.push(format!("      description: {}", edition.description));
    }
    if let Some(bytes) = edition.total_bytes {
        lines.push(format!("      image size: {}", format_size(bytes)));
    }

    lines
}

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("cannot open {path}: {source}")]
    Open {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("not an ISO, WIM or ESD file: {path}")]
    UnknownFormat { path: PathBuf },
}

/// Find out which container a file is, and read its fixed fields.
pub fn probe(path: impl AsRef<Path>) -> Result<ImageInfo, ImageError> {
    let path = path.as_ref();
    let mut file = File::open(path).map_err(|source| ImageError::Open {
        path: path.to_path_buf(),
        source,
    })?;

    let metadata = file.metadata().map_err(|source| ImageError::Read {
        path: path.to_path_buf(),
        source,
    })?;

    let mut magic = [0u8; 8];
    let has_wim_magic = file
        .read_exact(&mut magic)
        .map(|_| &magic == WIM_MAGIC)
        .unwrap_or(false);

    if has_wim_magic {
        let header_size = read_u32_at(&mut file, path, WIM_HEADER_SIZE_OFFSET)?;
        let version = read_u32_at(&mut file, path, WIM_VERSION_OFFSET)?;
        let image_count = read_u32_at(&mut file, path, WIM_IMAGE_COUNT_OFFSET)?;

        let is_esd = path
            .extension()
            .map(|ext| ext.eq_ignore_ascii_case("esd"))
            .unwrap_or(false);

        // The helper owns the image list. It reads the file we already have
        // open, so a large WIM is opened once. A failure here must not hide
        // the facts we already read from the header.
        let path_text = path.to_string_lossy();
        let (editions, editions_error) =
            match hybridkit_dism::read_open_image(&mut file, &path_text) {
                Ok(info) => (info.indexes.into_iter().map(edition_from_dism).collect(), None),
                Err(error) => (Vec::new(), Some(error.to_string())),
            };

        return Ok(ImageInfo {
            path: path.to_path_buf(),
            kind: if is_esd {
                ImageKind::Esd
            } else {
                ImageKind::Wim
            },
            size_bytes: metadata.len(),
            volume_label: None,
            wim_header_size: Some(header_size),
            wim_version: Some(version),
            wim_image_count: Some(image_count),
            editions,
            editions_error,
        });
    }

    let mut signature = [0u8; 5];
    let has_iso_signature = file
        .seek(SeekFrom::Start(ISO_SIGNATURE_OFFSET))
        .and_then(|_| file.read_exact(&mut signature))
        .map(|_| &signature == ISO_SIGNATURE)
        .unwrap_or(false);

    if !has_iso_signature {
        return Err(ImageError::UnknownFormat {
            path: path.to_path_buf(),
        });
    }

    Ok(ImageInfo {
        path: path.to_path_buf(),
        kind: ImageKind::Iso,
        size_bytes: metadata.len(),
        volume_label: read_iso_volume_label(&mut file, path)?,
        wim_header_size: None,
        wim_version: None,
        wim_image_count: None,
        editions: Vec::new(),
        editions_error: None,
    })
}

impl Edition {
    /// Parse the 3rd dotted component (OS build number) from `version`, if present.
    pub fn build_number(&self) -> Option<u32> {
        let ver = self.version.as_deref()?;
        ver.split('.').nth(2)?.parse::<u32>().ok()
    }

    /// Infer `"win10"` or `"win11"` from the edition's build number or name.
    pub fn os_family(&self) -> Option<&'static str> {
        if let Some(build) = self.build_number() {
            return Some(if build >= 22000 { "win11" } else { "win10" });
        }
        let lower = self.name.to_ascii_lowercase();
        if lower.contains("windows 11") {
            Some("win11")
        } else if lower.contains("windows 10") {
            Some("win10")
        } else {
            None
        }
    }
}
fn edition_from_dism(index: hybridkit_dism::IndexInfo) -> Edition {
    Edition {
        index: index.index,
        name: index.name,
        description: index.description,
        edition_id: index.edition_id,
        total_bytes: index.total_bytes,
        display_name: index.display_name,
        arch: index.arch,
        version: index.version,
        languages: index.languages,
    }
}

fn read_u32_at(file: &mut File, path: &Path, offset: u64) -> Result<u32, ImageError> {
    file.seek(SeekFrom::Start(offset))
        .and_then(|_| read_u32(file))
        .map_err(|source| ImageError::Read {
            path: path.to_path_buf(),
            source,
        })
}

fn read_u32(file: &mut File) -> std::io::Result<u32> {
    let mut bytes = [0u8; 4];
    file.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_iso_volume_label(file: &mut File, path: &Path) -> Result<Option<String>, ImageError> {
    let mut raw = [0u8; ISO_VOLUME_LABEL_LEN];
    file.seek(SeekFrom::Start(ISO_VOLUME_LABEL_OFFSET))
        .and_then(|_| file.read_exact(&mut raw))
        .map_err(|source| ImageError::Read {
            path: path.to_path_buf(),
            source,
        })?;

    let label: String = raw
        .iter()
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                byte as char
            } else {
                ' '
            }
        })
        .collect();
    let label = label.trim().to_string();

    Ok(if label.is_empty() { None } else { Some(label) })
}

/// Size facts for `measure`: the file and the editions it lists.
#[derive(Debug, Clone)]
pub struct Measurement {
    pub path: PathBuf,
    pub kind: ImageKind,
    pub size_bytes: u64,
    pub editions: usize,
    /// Editions that list an image size, and the sum of those sizes.
    pub sized_editions: usize,
    pub editions_bytes: u64,
}

impl Measurement {
    /// Report lines for display. The CLI prints them; the GUI shows them.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!("{}: measure {}", crate::tool_name(), self.path.display()),
            format!("  kind: {}", self.kind.label()),
            format!("  file size: {}", format_size(self.size_bytes)),
            format!("  editions: {}", self.editions),
        ];
        if self.sized_editions > 0 {
            lines.push(format!(
                "  editions with size: {} of {}, total {}",
                self.sized_editions,
                self.editions,
                format_size(self.editions_bytes)
            ));
        }
        lines
    }
}

/// Probe an image and add up the edition sizes it lists.
pub fn measure(path: impl AsRef<Path>) -> Result<Measurement, ImageError> {
    let info = probe(path)?;
    let mut sized_editions = 0;
    let mut editions_bytes = 0;

    for edition in &info.editions {
        if let Some(bytes) = edition.total_bytes {
            sized_editions += 1;
            editions_bytes += bytes;
        }
    }

    Ok(Measurement {
        path: info.path,
        kind: info.kind,
        size_bytes: info.size_bytes,
        editions: info.editions.len(),
        sized_editions,
        editions_bytes,
    })
}

/// Short human-readable size, for example `4.7 GiB`.
pub fn format_size(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;

    let exact = bytes.to_string();
    let size = bytes as f64;

    if size >= GIB {
        format!("{:.2} GiB ({exact} bytes)", size / GIB)
    } else if size >= MIB {
        format!("{:.2} MiB ({exact} bytes)", size / MIB)
    } else {
        format!("{exact} bytes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("hybridkit-core-test-{name}"))
    }

    fn write_iso(path: &Path, label: &str) {
        let mut bytes = vec![0u8; 2048 * 20];
        bytes[0x8000] = 1;
        bytes[0x8001..0x8006].copy_from_slice(ISO_SIGNATURE);
        bytes[0x8006] = 1;
        let label = label.as_bytes();
        bytes[0x8028..0x8028 + label.len()].copy_from_slice(label);
        std::fs::write(path, bytes).expect("write test ISO");
    }

    fn write_wim(path: &Path, xml: &str) {
        const HEADER: usize = 208;
        const RESOURCE: usize = 0x48;
        let xml = xml.as_bytes();
        let mut bytes = vec![0u8; HEADER + xml.len()];
        bytes[0..8].copy_from_slice(WIM_MAGIC);
        bytes[8..12].copy_from_slice(&(HEADER as u32).to_le_bytes());
        bytes[0x0C..0x10].copy_from_slice(&0x0001_0D00u32.to_le_bytes());
        bytes[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
        bytes[RESOURCE + 8..RESOURCE + 16].copy_from_slice(&(HEADER as u64).to_le_bytes());
        bytes[RESOURCE + 16..RESOURCE + 24].copy_from_slice(&(xml.len() as u64).to_le_bytes());
        bytes[HEADER..].copy_from_slice(xml);
        std::fs::write(path, bytes).expect("write test WIM");
    }

    #[test]
    fn reads_an_iso_volume_label() {
        let path = temp_path("label.iso");
        write_iso(&path, "HYBRIDKIT_TEST");

        let info = probe(&path).expect("probe the test ISO");

        assert_eq!(info.kind, ImageKind::Iso);
        assert_eq!(info.volume_label.as_deref(), Some("HYBRIDKIT_TEST"));
        assert_eq!(info.size_bytes, 2048 * 20);
        assert!(info.editions.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn reads_wim_editions_through_the_dism_helper() {
        let path = temp_path("editions.wim");
        write_wim(
            &path,
            "<WIM><IMAGE INDEX=\"1\"><NAME>Windows 11 Pro</NAME>\
             <EDITIONID>Professional</EDITIONID><TOTALBYTES>1073741824</TOTALBYTES>\
             </IMAGE></WIM>",
        );

        let info = probe(&path).expect("probe the test WIM");

        assert_eq!(info.kind, ImageKind::Wim);
        assert_eq!(info.wim_image_count, Some(1));
        assert_eq!(info.editions.len(), 1);
        assert_eq!(info.editions[0].name, "Windows 11 Pro");
        assert_eq!(info.editions[0].edition_id, "Professional");

        let summary = info.summary().join("\n");
        assert!(summary.contains("edition 1: Windows 11 Pro"));
        assert!(summary.contains("edition ID: Professional"));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn marks_an_esd_by_its_extension() {
        let path = temp_path("editions.esd");
        write_wim(&path, "<WIM></WIM>");

        let info = probe(&path).expect("probe the test ESD");

        assert_eq!(info.kind, ImageKind::Esd);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn keeps_header_facts_when_the_xml_is_broken() {
        let path = temp_path("broken-xml.wim");
        write_wim(&path, "not xml at all");

        let info = probe(&path).expect("probe the broken test WIM");

        assert!(info.editions.is_empty());
        assert!(info.editions_error.is_some());
        assert!(info.summary().join("\n").contains("editions: cannot read"));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_a_file_that_is_not_an_image() {
        let path = temp_path("plain.txt");
        std::fs::write(&path, b"hello").expect("write test file");

        let error = probe(&path).expect_err("must reject the file");

        assert!(matches!(error, ImageError::UnknownFormat { .. }));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn reports_a_missing_file() {
        let path = temp_path("does-not-exist.iso");

        let error = probe(&path).expect_err("must fail on a missing file");

        assert!(matches!(error, ImageError::Open { .. }));
    }

    #[test]
    fn measures_a_wim_and_sums_edition_sizes() {
        let path = temp_path("measure.wim");
        write_wim(
            &path,
            "<WIM><IMAGE INDEX=\"1\"><NAME>Windows 11 Pro</NAME>\
             <TOTALBYTES>1073741824</TOTALBYTES></IMAGE>\
             <IMAGE INDEX=\"2\"><NAME>Windows 11 Home</NAME></IMAGE></WIM>",
        );

        let report = measure(&path).expect("measure the test WIM");

        assert_eq!(report.kind, ImageKind::Wim);
        assert_eq!(report.editions, 2);
        assert_eq!(report.sized_editions, 1);
        assert_eq!(report.editions_bytes, 1073741824);
        let text = report.lines().join("\n");
        assert!(text.contains("editions: 2"), "{text}");
        assert!(text.contains("editions with size: 1 of 2"), "{text}");

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measures_an_iso_without_editions() {
        let path = temp_path("measure.iso");
        write_iso(&path, "MEASURE_TEST");

        let report = measure(&path).expect("measure the test ISO");

        assert_eq!(report.kind, ImageKind::Iso);
        assert_eq!(report.editions, 0);
        let text = report.lines().join("\n");
        assert!(text.contains("file size:"), "{text}");
        assert!(!text.contains("editions with size"), "{text}");

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measure_reports_a_missing_file() {
        let error = measure(temp_path("measure-missing.iso")).expect_err("must fail");
        assert!(matches!(error, ImageError::Open { .. }));
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_size(512), "512 bytes");
        assert_eq!(format_size(1024 * 1024), "1.00 MiB (1048576 bytes)");
        assert_eq!(
            format_size(5 * 1024 * 1024 * 1024),
            "5.00 GiB (5368709120 bytes)"
        );
    }
}
