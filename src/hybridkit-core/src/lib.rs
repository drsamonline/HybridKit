//! HybridKit core library.
//!
//! This crate owns the plan model, presets, debloat/tweak rules,
//! deep-removal tiers, WinRust integration model, boot-media catalog,
//! multiboot logic, config load and validation, image probing, and audit model.
//!
//! Windows-only. Editing targets are Windows 10 and 11 only.

pub mod config;
pub mod image;
pub mod plan;
pub mod deep;
pub mod rust_tools;
pub mod bootmedia;
pub mod multiboot;
pub mod audit;
pub mod wizard;
pub mod build;
pub mod selftest;
pub mod doctor;

/// Tool identity used by the CLI and GUI.
pub fn tool_name() -> &'static str {
    "HybridKit"
}

/// Tool author credit.
pub fn tool_author() -> &'static str {
    "Dr. Sohil Momin"
}

/// Tool project website URL.
pub fn tool_website() -> &'static str {
    "https://drsamonline.github.com"
}

/// Short display host for the project website.
pub fn tool_website_display() -> &'static str {
    "drsamonline.github.com"
}

/// Tool version placeholder until a real versioning scheme is picked.
pub fn tool_version() -> &'static str {
    "0.1.0-skeleton"
}
