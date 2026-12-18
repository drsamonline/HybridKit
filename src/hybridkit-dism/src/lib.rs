//! HybridKit DISM helper.
//!
//! This is a small Rust helper for the DISM operations HybridKit needs.
//! It starts offline only and read-first.
//!
//! Read path today: open a WIM or ESD, check the header, read the XML
//! metadata, and list the images (editions, arch, build, languages).
//! Nothing is changed on disk.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Size of the fixed WIM header.
pub const WIM_HEADER_SIZE: usize = 208;
/// Magic at the start of a WIM or ESD file.
const WIM_MAGIC: &[u8; 8] = b"MSWIM\0\0\0";
/// Upper limit for the XML metadata. Real files use a few megabytes.
const MAX_XML_BYTES: u64 = 32 * 1024 * 1024;

/// Offset and size of the XML metadata inside the WIM header.
const XML_RESOURCE_OFFSET: usize = 0x48;
/// Size of one resource header inside the WIM header.
const RESOURCE_HEADER_SIZE: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    pub path: String,
    pub kind: String,
    /// Number of images the header claims.
    pub image_count: u32,
    /// WIM format version, for example `0x00010d00`.
    pub version: u32,
    pub indexes: Vec<IndexInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexInfo {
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

/// Host DISM capability probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DismHostStatus {
    pub dism_path: Option<PathBuf>,
    pub available: bool,
}

/// Probe whether `dism.exe` is present on this Windows host.
pub fn host_status() -> DismHostStatus {
    let mut candidates = Vec::new();
    if let Some(root) = std::env::var_os("SystemRoot") {
        let root = PathBuf::from(root);
        candidates.push(root.join("System32").join("dism.exe"));
        candidates.push(root.join("Sysnative").join("dism.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Windows\System32\dism.exe"));

    let found = candidates.into_iter().find(|path| path.is_file());
    DismHostStatus {
        available: found.is_some(),
        dism_path: found,
    }
}

/// Validate a mount directory path before passing it to any DISM helper.
pub fn validate_mount_dir(path: &Path) -> Result<(), DismError> {
    if path.as_os_str().is_empty() {
        return Err(DismError::Refused("mount directory is empty".to_string()));
    }
    if !path.is_dir() {
        return Err(DismError::Image(format!(
            "mount directory does not exist: {}",
            path.display()
        )));
    }
    Ok(())
}

/// Read an offline image and list its indexes (editions).
///
/// Read-only: this opens the file, reads the header and the XML metadata,
/// and closes it. It does not mount or change the image.
pub fn read_image(path: &str) -> Result<ImageInfo, DismError> {
    let mut file =
        File::open(path).map_err(|error| DismError::Image(format!("cannot open {path}: {error}")))?;

    read_open_image(&mut file, path)
}

/// Read an image from a file the caller already opened.
///
/// The caller keeps the handle open. This function seeks where it needs to,
/// so the file may be at any position.
pub fn read_open_image(file: &mut File, path: &str) -> Result<ImageInfo, DismError> {
    let file_len = file
        .metadata()
        .map_err(|error| DismError::Image(format!("cannot read the size of {path}: {error}")))?
        .len();

    if file_len < WIM_HEADER_SIZE as u64 {
        return Err(DismError::Image(format!(
            "file is too small to be a WIM or ESD: {path}"
        )));
    }

    let mut header = [0u8; WIM_HEADER_SIZE];
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.read_exact(&mut header))
        .map_err(|error| DismError::Image(format!("cannot read the header of {path}: {error}")))?;

    if &header[0..8] != WIM_MAGIC {
        return Err(DismError::Image(format!(
            "not a WIM or ESD file: {path}"
        )));
    }

    let header_size = u32::from_le_bytes(header[8..12].try_into().expect("4 bytes"));
    if header_size as usize != WIM_HEADER_SIZE {
        return Err(DismError::Image(format!(
            "unsupported WIM header size {header_size} in {path}"
        )));
    }

    let version = u32::from_le_bytes(header[0x0C..0x10].try_into().expect("4 bytes"));
    let image_count = u32::from_le_bytes(header[0x2C..0x30].try_into().expect("4 bytes"));
    let is_esd = std::path::Path::new(path)
        .extension()
        .map(|ext| ext.eq_ignore_ascii_case("esd"))
        .unwrap_or(false);

    let xml = read_xml_metadata(file, &header, file_len)?;
    let indexes = parse_indexes(&xml);

    Ok(ImageInfo {
        path: path.to_string(),
        kind: if is_esd { "ESD" } else { "WIM" }.to_string(),
        image_count,
        version,
        indexes,
    })
}

/// Read the XML metadata block named in the header.
///
/// The resource header holds 8 bytes of flags, then the offset and the size.
/// Two field orders exist in the wild, so both are tried and the one that
/// points at readable XML wins.
fn read_xml_metadata(
    file: &mut File,
    header: &[u8; WIM_HEADER_SIZE],
    file_len: u64,
) -> Result<Vec<u8>, DismError> {
    let resource = &header[XML_RESOURCE_OFFSET..XML_RESOURCE_OFFSET + RESOURCE_HEADER_SIZE];
    let first = u64::from_le_bytes(resource[8..16].try_into().expect("8 bytes"));
    let second = u64::from_le_bytes(resource[16..24].try_into().expect("8 bytes"));

    let candidates = [(first, second), (second, first)];

    for (offset, size) in candidates {
        if !(32..=MAX_XML_BYTES).contains(&size) {
            continue;
        }
        if offset.checked_add(size).is_none_or(|end| end > file_len) {
            continue;
        }

        let mut buffer = vec![0u8; size as usize];
        if file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(&mut buffer))
            .is_err()
        {
            continue;
        }

        if looks_like_xml(&buffer) {
            return Ok(buffer);
        }
    }

    Err(DismError::Image(
        "cannot find the XML metadata in this image".to_string(),
    ))
}

fn looks_like_xml(bytes: &[u8]) -> bool {
    let start = if bytes.starts_with(&[0xFF, 0xFE]) {
        // UTF-16 little endian: skip the byte order mark.
        &bytes[2..]
    } else {
        bytes
    };

    if start.starts_with(&[b'<', 0]) {
        // UTF-16 little endian without a byte order mark.
        return true;
    }

    let head = &start[..start.len().min(64)];
    head.starts_with(b"<") || head.windows(4).any(|window| window == b"<WIM")
}

/// Turn the XML metadata into one entry per image.
fn parse_indexes(xml: &[u8]) -> Vec<IndexInfo> {
    let text = decode_xml(xml);
    let mut indexes = Vec::new();
    let mut rest = text.as_str();

    while let Some(start) = rest.find("<IMAGE ") {
        let block = &rest[start..];
        let end = block.find("</IMAGE>").map_or(block.len(), |end| end + 8);
        let block = &block[..end];

        if let Some(index) = attribute(block, "INDEX").and_then(|value| value.parse().ok()) {
            indexes.push(IndexInfo {
                index,
                name: tag_text(block, "NAME").unwrap_or_default(),
                description: tag_text(block, "DESCRIPTION").unwrap_or_default(),
                edition_id: tag_text(block, "EDITIONID").unwrap_or_default(),
                total_bytes: tag_text(block, "TOTALBYTES").and_then(|value| value.parse().ok()),
                display_name: tag_text(block, "DISPLAYNAME").unwrap_or_default(),
                arch: parse_arch(block),
                version: parse_version(block),
                languages: all_tag_texts(block, "LANGUAGE"),
            });
        }

        rest = &rest[start + end..];
    }

    indexes
}

fn parse_arch(block: &str) -> Option<String> {
    let raw = tag_text(block, "ARCH")?;
    let label = match raw.as_str() {
        "0" => "x86",
        "5" => "arm",
        "6" => "ia64",
        "9" => "x64",
        "12" => "arm64",
        other => other,
    };
    Some(label.to_string())
}

fn parse_version(block: &str) -> Option<String> {
    let ver_block = match (block.find("<VERSION>"), block.find("</VERSION>")) {
        (Some(start), Some(end)) if end > start => &block[start..end],
        _ => block,
    };
    let major = tag_text(ver_block, "MAJOR")?;
    let minor = tag_text(ver_block, "MINOR")?;
    let build = tag_text(ver_block, "BUILD")?;
    match tag_text(ver_block, "SPBUILD") {
        Some(sp) if !sp.is_empty() => Some(format!("{major}.{minor}.{build}.{sp}")),
        _ => Some(format!("{major}.{minor}.{build}")),
    }
}

/// Decode UTF-16 little endian or UTF-8 XML.
fn decode_xml(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.len() >= 2 && bytes[1] == 0 {
        // UTF-16 little endian without a byte order mark.
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn decode_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Read an attribute of the opening tag, for example `INDEX="1"`.
fn attribute(block: &str, name: &str) -> Option<String> {
    let pattern = format!("{name}=\"");
    let start = block.find(&pattern)? + pattern.len();
    let end = block[start..].find('"')? + start;
    Some(decode_entities(&block[start..end]))
}

/// Read the text of the first `<TAG>text</TAG>` in the block.
fn tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(decode_entities(block[start..end].trim()))
}

/// Read every `<TAG>text</TAG>` occurrence in the block.
fn all_tag_texts(block: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut results = Vec::new();
    let mut rest = block;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(&close) else {
            break;
        };
        let text = decode_entities(after[..end].trim());
        if !text.is_empty() && !results.contains(&text) {
            results.push(text);
        }
        rest = &after[end + close.len()..];
    }
    results
}

#[derive(Debug, thiserror::Error)]
pub enum DismError {
    #[error("Image error: {0}")]
    Image(String),

    #[error("Operation refused: {0}")]
    Refused(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const EDITIONS_XML: &str = r#"<WIM>
<IMAGE INDEX="1">
<NAME>Windows 10 Pro</NAME>
<DESCRIPTION>Windows 10 Pro</DESCRIPTION>
<EDITIONID>Professional</EDITIONID>
<TOTALBYTES>5368709120</TOTALBYTES>
</IMAGE>
<IMAGE INDEX="2">
<NAME>Windows 10 Home</NAME>
<EDITIONID>Core</EDITIONID>
</IMAGE>
</WIM>"#;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("hybridkit-test-{name}"))
    }

    /// Build a small but valid WIM: 208-byte header plus XML metadata.
    fn make_wim(path: &PathBuf, xml: &[u8]) {
        let xml_offset = WIM_HEADER_SIZE as u64;
        let mut bytes = vec![0u8; WIM_HEADER_SIZE + xml.len()];
        bytes[0..8].copy_from_slice(WIM_MAGIC);
        bytes[8..12].copy_from_slice(&(WIM_HEADER_SIZE as u32).to_le_bytes());
        bytes[0x0C..0x10].copy_from_slice(&0x0001_0D00u32.to_le_bytes());
        bytes[0x2C..0x30].copy_from_slice(&2u32.to_le_bytes());

        let resource = XML_RESOURCE_OFFSET;
        bytes[resource + 8..resource + 16].copy_from_slice(&xml_offset.to_le_bytes());
        bytes[resource + 16..resource + 24].copy_from_slice(&(xml.len() as u64).to_le_bytes());

        bytes[WIM_HEADER_SIZE..].copy_from_slice(xml);
        std::fs::write(path, bytes).expect("write test WIM");
    }

    #[test]
    fn reads_both_editions_from_xml() {
        let path = temp_path("two-editions.wim");
        make_wim(&path, EDITIONS_XML.as_bytes());

        let info = read_image(path.to_str().unwrap()).expect("read the test WIM");

        assert_eq!(info.image_count, 2);
        assert_eq!(info.indexes.len(), 2);
        assert_eq!(info.indexes[0].name, "Windows 10 Pro");
        assert_eq!(info.indexes[0].edition_id, "Professional");
        assert_eq!(info.indexes[0].total_bytes, Some(5_368_709_120));
        assert_eq!(info.indexes[1].name, "Windows 10 Home");
        assert_eq!(info.indexes[1].description, "");

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn reads_arch_version_languages_and_xml_entities() {
        let xml = r#"<WIM><IMAGE INDEX="1"><NAME>Windows 11 Pro &amp; Workstation</NAME><DISPLAYNAME>Win11 Pro</DISPLAYNAME><EDITIONID>Professional</EDITIONID><WINDOWS><ARCH>9</ARCH><VERSION><MAJOR>10</MAJOR><MINOR>0</MINOR><BUILD>26100</BUILD><SPBUILD>1742</SPBUILD></VERSION><LANGUAGES><LANGUAGE>en-US</LANGUAGE><LANGUAGE>en-GB</LANGUAGE></LANGUAGES></WINDOWS></IMAGE></WIM>"#;
        let path = temp_path("rich-meta.wim");
        make_wim(&path, xml.as_bytes());

        let info = read_image(path.to_str().unwrap()).expect("read rich XML");
        assert_eq!(info.indexes.len(), 1);
        let idx = &info.indexes[0];
        assert_eq!(idx.name, "Windows 11 Pro & Workstation");
        assert_eq!(idx.display_name, "Win11 Pro");
        assert_eq!(idx.arch.as_deref(), Some("x64"));
        assert_eq!(idx.version.as_deref(), Some("10.0.26100.1742"));
        assert_eq!(idx.languages, vec!["en-US", "en-GB"]);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn reads_from_a_file_that_is_not_at_the_start() {
        let path = temp_path("seeked.wim");
        make_wim(&path, EDITIONS_XML.as_bytes());

        let mut file = File::open(&path).expect("open the test WIM");
        file.seek(SeekFrom::Start(150)).expect("move the file position");

        let info = read_open_image(&mut file, path.to_str().unwrap())
            .expect("the reader must seek to the start itself");

        assert_eq!(info.indexes.len(), 2);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn reads_utf16_xml() {
        let path = temp_path("utf16.wim");
        let mut xml = vec![0xFF, 0xFE];
        for unit in EDITIONS_XML.encode_utf16() {
            xml.extend_from_slice(&unit.to_le_bytes());
        }
        make_wim(&path, &xml);

        let info = read_image(path.to_str().unwrap()).expect("read the UTF-16 WIM");

        assert_eq!(info.indexes.len(), 2);
        assert_eq!(info.indexes[1].edition_id, "Core");

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_a_file_that_is_not_wim() {
        let path = temp_path("not-a-wim.bin");
        std::fs::write(&path, vec![0u8; 4096]).expect("write test file");

        let error = read_image(path.to_str().unwrap()).expect_err("must reject the file");
        assert!(matches!(error, DismError::Image(_)));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_a_truncated_header() {
        let path = temp_path("truncated.wim");
        std::fs::write(&path, b"MSWIM\0\0\0").expect("write test file");

        let error = read_image(path.to_str().unwrap()).expect_err("must reject the file");
        assert!(matches!(error, DismError::Image(_)));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn validate_mount_dir_refuses_missing_or_empty_paths() {
        assert!(matches!(
            validate_mount_dir(Path::new("")),
            Err(DismError::Refused(_))
        ));
        assert!(matches!(
            validate_mount_dir(Path::new("C:/no-such-hybridkit-mount-dir")),
            Err(DismError::Image(_))
        ));
    }
}
