# Audit — HybridKit image debloat, tweak & Rust suite builder

**Repository:** https://github.com/drsamonline/HybridKit
**Audit date:** 2026-12-18
**Version audited:** 0.1.0-skeleton
**Auditor:** static analysis + test execution where the toolchain allowed

## How this audit was run

| Check | Tool | Result |
| --- | --- | --- |
| Repository cloned from GitHub and compared with the delivered archive | `git clone` | matches |
| All JSON config and data files parsed | `python json.load` | all files parsed, 0 invalid |
| Python byte-compiled | `python -m py_compile` | n/a — no Python |
| Python linted | `ruff check` (default rules) | n/a |
| Python test suite | `pytest gui/tests` | n/a |
| Workflow YAML parsed | `yaml.safe_load` | new `ci.yml` and `release.yml` both parse |
| Repository's own doc guard | `docs/check_docs.py` | n/a |
| Rust compiled / tested | `cargo test` | **not run** |
| .NET compiled / tested | `dotnet build` / `dotnet test` | **not run** |

### What could not be verified here, and why

The audit ran on Linux with no Rust toolchain, no .NET SDK and no C compiler, and the
sandbox cannot reach `static.rust-lang.org` or `dot.net`. So:

- **No `cargo build`, `cargo test`, `cargo clippy` or `dotnet build` was executed.** Any statement
  below about Rust or C# behaviour comes from reading the code, not from running it.
- **No Windows behaviour was observed.** WPF windows, `winpeshl.ini`, registry writes, WMI
  queries and `winget`/`officec2rclient` interactions are all outside what this environment can run.
- The first GitHub Actions run on `windows-latest` is the real proof for anything compiled.

Where a claim rests on reading code rather than running it, the finding says so.

## Verified findings

- **No `.github/` directory at all** — no CI, no release workflow — while the repository
  carries committed binaries in `bin/` (`hybridkit-gui.exe` 5.7 MB, `hybridkit-cli.exe` 1.1 MB,
  6.8 MB together). Added a CI workflow (workspace test, advisory clippy, release build) and a
  tagged release workflow that stages the binaries, `config/` and SHA-256 checksums.
- **No `CONTRIBUTING.md`, no `CHANGELOG.md`, no `.gitattributes`.** All three added. The
  contributing guide records the safety invariants the code already implements: never mutate a
  source image, keep the protected-service list, keep `lean` and `extreme` separate.
- All 13 files under `config/` parse as valid JSON.
- 208 `#[test]` functions across the workspace — the largest Rust test surface in the portfolio,
  and until now nothing ran them automatically.
- The workspace is four crates with a shared core: `hybridkit-core` (plan, build, config, audit,
  doctor, selftest, wizard), `hybridkit-dism` (WIM/ESD/ISO), `hybridkit-cli`, `hybridkit-gui`.
  That separation is the right shape for this problem.

## Observations from reading the code

- **Version is `0.1.0-skeleton`.** A public repository whose workspace version says "skeleton"
  invites the assumption that nothing works. Either move to `0.1.0` or state clearly in the README
  what is implemented versus stubbed.
- **147 `unwrap`/`expect`/`panic!` sites under `src/`.** Many are inside inline `#[cfg(test)]`
  modules and are fine there. The production ones are worth an inventory: in a tool that stages
  destructive image modifications, a panic is a failed build rather than a lost machine, so the
  risk is bounded — but a panic mid-staging leaves a half-written output directory.
- `hybridkit-gui/main.rs` is ~3,600 lines. A single-file GUI is a deliberate choice in this
  family (the sibling GUIs are similar), but it is the file most likely to become unmaintainable.
- `bin/` holds compiled `.exe` files. Committing binaries means every clone pays 6.8 MB and the
  binaries can silently drift from the source. Release assets are the better home.

## Risks worth tracking

1. **Committed binaries drifting from source.** A user who downloads the repo gets a binary
   that may not match `src/`. Either delete `bin/` or add a CI check that rebuilds and compares.
2. **The clippy gate is advisory, deliberately.** It is set to warn rather than fail so the first
   run cannot go red on an unverified workspace. Tighten it to `-D warnings` once a green run is
   on record — leaving it advisory long-term means warnings accumulate.
3. **Safety claims in the README are unverified here.** "Protects critical system services",
   "enforces checksum verification", "isolates lean vs extreme" — each needs a test that fails if
   the invariant is broken, and none could be executed in this environment.

## Changed in this pass

- Added `.github/workflows/ci.yml` and `.github/workflows/release.yml`.
- Added `CONTRIBUTING.md`, `CHANGELOG.md`, `.gitattributes`.
- Added `docs/AUDIT.md` and `docs/PLAN.md`.

## Not verified — test these on Windows

1. `cargo test --workspace` on Windows — 208 tests, never yet run in CI.
2. `cargo clippy --workspace --all-targets -- -W clippy::all`, then decide whether to promote it
   to `-D warnings`.
3. `cargo build --workspace --release` and a full staging run against a scratch ISO, verifying the
   source image is untouched afterwards (compare hashes).
4. The GUI wizard, end to end, on a Windows 10 and a Windows 11 target.
