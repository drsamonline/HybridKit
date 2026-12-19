# HybridKit — Windows 10/11 Image Debloat, Tweak & Rust Suite Builder

<!-- visual:start -->
<p align="center">
  <img src="assets/readme/card.svg" alt="HybridKit: Offline-first, open source - no account, no telemetry." width="100%">
</p>
<!-- visual:end -->

**Author:** Dr. Sohil Momin ([drsamonline.github.com](https://drsamonline.github.com))  
**License:** [MIT](LICENSE) (`SPDX-License-Identifier: MIT`)

`HybridKit` is an offline Windows 10/11 customization, debloat, registry optimization, and Rust tool-integration suite featuring a shared domain core (`hybridkit-core`), WIM/ESD/ISO inspector (`hybridkit-dism`), CLI (`hybridkit-cli`), and Windows 10 Metro multi-page GUI + 7-page Guided Wizard (`hybridkit-gui`).

## Features

- **20 Curated Profiles (`config/presets.json`):** `safe`, `lean`, `working`, `office`, `laptop`, `desktop`, `privacy`, `developer`, `performance`, `gaming`, `gamer`, `extreme`, `vm`, `server-lite`, `minimal`, `tiny`, `barebone`, `kiosk`, `custom`, and `unsafe-lab`.
- **Non-Destructive Offline Build Staging:** Generates `firstboot/tweaks.reg`, `apply-firstboot.ps1`, `apply-firstboot.cmd`, `dism-offline-commands.txt`, `install-rust-tools.ps1`, `build-manifest.json`, and `README-BUILD.txt` without mutating source ISOs.
- **Safety Invariants:** Protects critical system services, validates OS family alignment (`auto`, `win10`, `win11`), enforces checksum verification (`boot-media.json`), and isolates `lean` vs `extreme` removal configs.

## Build & Verify (Windows x64)

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings -W dead_code -W unused
cargo build --workspace --release
```

See [docs/PROJECT.md](docs/PROJECT.md) and [docs/build-state.md](docs/build-state.md) for architecture and state notes.