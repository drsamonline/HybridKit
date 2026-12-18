# Changelog

## [Unreleased]
### Added
- GitHub Actions CI (workspace test, advisory clippy, release build) and a tagged release workflow that stages binaries, `config/` and SHA-256 checksums.
- `CONTRIBUTING.md` with the safety invariants contributors must preserve.
- `.gitattributes` so PowerShell/BAT stay CRLF and binaries are not line-ending mangled.

### Changed
- No functional change in this release; this entry records the repository scaffolding only.

## [0.1.0-skeleton] - 2026-12-16
### Added
- Initial import: `hybridkit-core`, `hybridkit-dism`, `hybridkit-cli` and `hybridkit-gui` workspace crates.
- 20 curated presets in `config/presets.json` and the offline build-staging pipeline.
