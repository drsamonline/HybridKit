# Plan — HybridKit image debloat, tweak & Rust suite builder

**Repository:** https://github.com/drsamonline/HybridKit
**Written:** 2026-12-18

## Where it stands

Four Rust crates for offline Windows image customisation: a shared core, a WIM/ESD/ISO
inspector, a CLI and a Metro-style GUI with a guided wizard, plus 20 curated presets as data. The
engineering shape is right — presets are data, staging is non-destructive, the core is separate
from both front-ends. It is also the least operationalised repo in the portfolio: no CI until now,
a `skeleton` version string, and 6.8 MB of committed binaries.

## Now — this fortnight

1. **Turn the safety invariants into tests.** One test per claim: a protected service is never
   removed by any preset; a checksum mismatch aborts the build; `lean` and `extreme` produce
   different removal sets. Acceptance: deleting an invariant makes a test fail.
2. **Decide the binaries question.** Either remove `bin/` and point the README at release assets,
   or add a CI job that rebuilds and byte-compares. Acceptance: the repo no longer ships a binary
   that can drift.
3. **Move off `0.1.0-skeleton`.** Cut `0.1.0` with a `CHANGELOG.md` entry that says what works and
   what is stubbed. Acceptance: the version in `Cargo.toml` matches the tag.

## Next — one to three months

4. **Promote clippy to blocking** after the first green run, and fix whatever it finds.
5. **Split `hybridkit-gui/main.rs`.** Even two modules — wizard flow and rendering — would halve the
   cost of the next change. Keep the single binary.
6. **A dry-run report as an artefact.** Every build emits a human-readable plan of exactly what will
   be removed, kept and written, before the user commits.

## Later — once the above is green

7. Signed builds and a published checksum manifest per release.
8. Import/export of a custom preset, so a tuned image profile can be shared.

## What to reuse from your own fleet

- **`ULTIMATE-WINDOWS-OPTIMIZER`** — documented, reversible Windows 10/11 debloat and
  performance tweaks in PowerShell. The overlap is real: its rule set and HybridKit's
  `config/tweaks.json` describe the same kind of change. One should consume the other.
- **`WinPERust`** — the sibling project: micro Windows PE and recovery media with the same
  staged, non-destructive build model and a 45-tool catalog. The two share a build-staging design
  and should share a crate for it.
- **`kosh`**, **`ziptastic`**, **`heavenzip`** — the CHCE compression stack for split, squeeze and
  verify. Relevant to WIM/ESD handling.
- **`trestle`**, **`savehorse`** — proven multi-crate Rust workspace patterns with a shared Win32
  layer.
- **`backup`** — snapshot before any change to the staging engine.


## Non-goals

- Never mutate the source ISO/WIM/ESD. All output is staged.
- No removal of a protected service, ever, by any preset.
- No network access during a build beyond the explicitly verified downloads.

## Definition of done per milestone

A milestone ships when `cargo test --workspace` is green in CI, every README safety claim has a
test behind it, and a release zip verifies against its published checksums.
