# Contributing to HybridKit

## Quality Gates
Run these before opening a pull request (Windows x64):

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -W clippy::all
cargo build --workspace --release
```

## Ground Rules
1. **Never mutate a source image.** All output is staged into a build directory; the input ISO/WIM/ESD is read-only.
2. **Keep the safety invariants.** Do not weaken the protected-service list in `config/services.json`, the `lean`/`extreme` separation, or the checksum verification step.
3. **Every new tweak needs a preset entry and a rollback note** in `docs/PROJECT.md`.
4. **Presets are data, not code.** Add profiles to `config/presets.json` rather than branching in Rust.
5. **No new dependencies without discussion.** The workspace is deliberately `std`-only where possible.

## Commit Style
Conventional Commits: `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`.
