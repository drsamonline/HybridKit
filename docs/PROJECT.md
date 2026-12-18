# Project: HybridKit

HybridKit is a Windows-only toolkit for customizing Windows 10 and Windows 11 images and systems. It debloats, tunes, and hardens an ISO/WIM/ESD or a live system. It is checklist-driven for deep removal, and it also offers easy presets and a wizard.

This project is a Rust tool with a CLI and a GUI.

## Goals

- Optimized OS that does not break.
- Debloated system with unnecessary features removed where safe.
- Low RAM, CPU, and GPU pressure where possible.
- Firewall required.
- Updates and other nonessential parts may be ignored or removed where safe.
- WinRust integration option to replace Windows Explorer and related features for performance.

## Scope

- Editing targets: Windows 10 and 11 only.
- Windows 7, 8, and 8.1 are removed from editing targets.
- Windows 7 PE remains as an optional boot extra only.
- Signed Windows files are never overwritten.
- Replacement strategies allowed: side-by-side, shortcut, default-handler, shell.
- Replacement strategies refused: service, unsupported.
- Deep removal tiers T0–T5 exist. T5 is always refused. `-ResetBase` is refused after T3.
- Defender and Update: stop, do not delete.
- Research and private use only. No redistribution. No activation bypass.

## Two profiles

- `lean`: Defender and Update on, firewall on.
- `extreme`: Defender and Update stopped at boot, firewall on.

## What the Rust tool is

- A CLI binary for automation and scripting.
- A GUI binary for interactive use.
- Both use the same core and the same config files.
- Both produce the same plan behavior and the same refusal rules.

## What stays separate

- Dism++ is a separate external tool with its own license.
- A small Rust DISM helper covers the operations HybridKit needs.
- Other helpers live in `extras/`: EasyBCD, Rufus, Everything, Autoruns, UniExtract, CD/DVD/ISO helpers, and boot extras.

## Where the docs are

- `docs/PROJECT.md` — this file.
- `docs/build-state.md` — build and test state, commands, gaps and next actions.

## Current state

- The Rust workspace builds and passes its tests: `hybridkit-core`, `hybridkit-dism`, `hybridkit-cli`, and `hybridkit-gui`.
- The CLI has all commands: `info`, `plan`, `wizard`, `build`, `rust`, `media`, `multiboot`, `list`, `shell`, `measure`, `doctor`, and `test`.
- The GUI has four tabs (`Inspect`, `Wizard`, `Build`, `Tools`) with interactive safety-tiered preset selection, keep/debloat/boot-extra toggles, plan preview/validation, build staging, and host diagnostics.
- `presets.json` provides 20 safety-tiered profiles (`safe`, `lean`, `working`, `office`, `laptop`, `desktop`, `privacy`, `developer`, `performance`, `gaming`, `gamer`, `extreme`, `vm`, `server-lite`, `minimal`, `tiny`, `barebone`, `kiosk`, `custom`, `unsafe-lab`) over the `lean` and `extreme` tuning postures, including a full manual `custom` profile.
- `build` stages first-boot artifacts (`tweaks.reg`, `apply-firstboot.ps1`, `apply-firstboot.cmd`, `dism-offline-commands.txt`, `README-BUILD.txt`, `deep-removal.txt`, `debloat.txt`, `rust-tools.txt`, and `build-manifest.json`); it does not mount or mutate the source image yet.
- MSVC (`C:\BuildTools\VC\Tools\MSVC\14.52.37025`) and Windows 10 SDK (`C:\Program Files (x86)\Windows Kits\10`) are installed globally at Machine level for all projects; the local `msvc/` directory has been removed.
- No Windows ISO is in `G:\WINWORK\iso\` yet, so image reads are tested with synthetic files.
