# Build state

State saved on `main` (not pushed) after the cleanup commit. Working tree clean.

## What is installed and working

- Rust: `stable-x86_64-pc-windows-msvc` (`rustc 1.100.1`, `cargo 1.100.1`, `clippy 0.1.100`) with global proxy binaries restored in `%USERPROFILE%\.cargo\bin`.
- Global C/C++ toolchain: MSVC `14.52.37025` installed globally at `C:\BuildTools\VC\Tools\MSVC\14.52.37025` and Windows SDK `10.0.28000.0` completed at `C:\Program Files (x86)\Windows Kits\10` (with Machine-level `PATH`, `INCLUDE`, `LIB`, `VCToolsInstallDir`, `VCToolsVersion`, `WindowsSdkDir`, `WindowsSDKVersion`).
- Cargo global config (`%USERPROFILE%\.cargo\config.toml`): uses `rust-lld.exe` linker, `jobs = 3`, `debug = "line-tables-only"`, and `git-fetch-with-cli = true`. `HybridKit/.cargo/config.toml` no longer hardcodes local `msvc` paths.

## What the build does today

- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings -W dead_code -W unused` pass cleanly with zero warnings.
- `cargo build --workspace --release` produces stripped optimized binaries staged in `bin\hybridkit-cli.exe` and `bin\hybridkit-gui.exe` (`hybridkit-gui.exe` compiles as `SUBSYSTEM:WINDOWS` in release builds so no background console window spawns).
- `hybridkit-cli doctor` verifies config, `dism.exe`, global MSVC, Windows SDK, `cargo`, `rustc`, and `winget` readiness.
- `hybridkit-cli info <file>` probes ISO/WIM/ESD metadata and matches WIM/ESD edition build numbers against `config/support-matrix.json` (showing Windows 10 / Windows 11 family, tier, and EOL).
- `hybridkit-cli plan <plan.json> [--json]` validates rules/IDs, checks OS family (`auto`, `win10`, `win11`) alignment, and runs `plan::analyze` (safety rating, estimated MB savings, VM recommendation, breakage warnings).
- `hybridkit-cli wizard` supports 20 presets (`safe`, `lean`, `working`, `office`, `laptop`, `desktop`, `privacy`, `developer`, `performance`, `gaming`, `gamer`, `extreme`, `vm`, `server-lite`, `minimal`, `tiny`, `barebone`, `kiosk`, `custom`, `unsafe-lab`), `--os <auto|win10|win11>`, plus granular overrides (`--profile`, `--tier`, `--deep`, `--tweaks`, `--tools`, `--multiboot-mode`, `--multiboot-sources`, `--reset-base`).
- `hybridkit-cli media <plan.json> [media-dir] [--verify]` checks presence and optionally verifies SHA-1 and byte size against `config/boot-media.json`.
- `hybridkit-cli build <plan.json> [build-dir] [--verify]` enforces profile separation (`lean` never loads `extreme.json`, `extreme` overrides matching `tweaks.json` entries), filters checklist items and OS-tagged registry tweaks for `target_os` (`win10` / `win11`), guards protected services, writes `firstboot/tweaks.reg`, `apply-firstboot.ps1`, `apply-firstboot.cmd`, `dism-offline-commands.txt`, `README-BUILD.txt`, `deep-removal.txt`, `debloat.txt`, `rust-tools.txt`, `install-rust-tools.ps1`, and `build-manifest.json`, and verifies staged build folders.
- `hybridkit-gui` (by Dr. Sohil Momin, `drsamonline.github.com`) renders a Windows Phone / Metro colorful square-tile multipage UI across the 4 main stages (`Inspect` 2 pages, guided 7-page `Wizard`, `Build` 2 pages, `Tools` 3 pages) with clickable step bars, `< Back` / `Next >` footers, resizable/hideable right-hand Live Output pane (`View -> Show Live Output Panel`, `[Hide]` header button, and status-bar toggle), non-duplicated controls, `Inspect -> Wizard` Windows 10/11 matrix detection, Target OS Metro cards (`Auto`, `Win 10`, `Win 11`), full Preset & Keep Tag lists with inline descriptions, `Select All` / `Clear All` batch controls, `"Load Plan..."`, and `Verify Build`.
- `hybridkit-cli info <file>` reads an ISO, WIM or ESD and prints the image
  facts, including the WIM editions.
- `hybridkit-cli list [section]` finds the config tree, loads it, and prints
  the presets, tools, tags, services, boot extras and checklist counts.
  Sections: `presets`, `tools`, `tags`, `services`, `boot`, `checklist`,
  `registry`, `debloat` (the wizard group names and their item ids),
  `replacements`, `matrix`.
- `hybridkit-cli plan <plan.json>` reads a plan, prints its fields, validates
  it, and exits 7 when a rule refuses it (T5, or `-ResetBase` after T3).
  It also checks every id the plan names against the loaded config tree:
  preset, profile, tweak, debloat item, deep item (from `checklist.json`),
  keep tag, boot extra and Rust tool. The preset's profile must match the
  plan profile. The plan `version` must equal the `schemaVersion` the config
  declares (there is no `versions.json`; the Windows version ids live in
  `support-matrix.json`). The loader reads `schemaVersion` from the five files
  that carry it and refuses the tree if they disagree. A multiboot plan must name mode `separate` or
  `combined` and sources that are ids in the support matrix. A missing or
  broken plan file, an unknown id, a preset and profile that disagree, a
  missing image kind or a wrong plan version exits 3. Only the T5 and
  ResetBase rules exit 7; `PlanError::is_refusal` decides which is which.
  `plan` and `wizard` print the plan fields from `core::plan::summary_lines`,
  so both front ends show the same text.
- `hybridkit-cli wizard [plan.json]` asks eight questions (target kind, image
  path, index for WIM/ESD, preset, extra keep tags, debloat choices, Rust
  profile, boot extras) and writes a plan with `plan::write_plan`. With any
  flag it asks nothing: `--kind`, `--image` (required), `--index`, `--preset`,
  `--keep`, `--debloat`, `--rust`, `--extras`, `--out`. Missing flags take
  their defaults. Bad flag syntax exits 2; a bad value exits 3 and writes
  nothing. The preset fills the profile, deep tier, keep tags, Rust profile
  and tweaks; kept tags drop the checklist items they protect, and blocked
  items are left out. Debloat choices are group names (`apps`, `features`,
  `tasks`, `services`, each adding its full config list) or exact item ids;
  each item is added once. An unknown item is refused later by the same id
  check as `plan`. The plan is validated with the same rules as `plan` before
  it is written, so a refusal exits 3 or 7 and writes nothing. `wizard` does
  not build, and multiboot is not set.
- `hybridkit-cli build <plan.json> [build-dir]` validates the plan with the
  same rules as `plan` (exit 7 on a refusal, 3 on a bad id, nothing built),
  probes the image, and writes a build folder: `firstboot/tweaks.reg`,
  `firstboot/deep-removal.txt`, `firstboot/debloat.txt` when the plan names
  debloat items, `firstboot/rust-tools.txt` and `build-manifest.json` with
  every step. Default folder is `<plan>.build` beside the plan. The build
  does not mount or change the source image yet; it writes the first-boot
  files and the manifest only.
- `hybridkit-cli rust [plan.json] [--install] [--winrust <file>]` lists the
  Rust tool catalog with the WinRust check entry, or a plan's tools and the
  install steps with the configured installer (`winget install --id ... -e
  --silent`, `cargo install ...`, or a manual github download step into the
  config `installRootDefault`). Without `--install` it only shows the steps.
  With `--install` it runs the `winget` and `cargo` steps, prints the manual
  github steps, and exits 1 if a step fails. When the plan names `winrust` and
  the config sets its `sha256`, it checks the local WinRust file (`--winrust`
  or the default path) before running: a mismatch exits 7, a missing file
  exits 3. With no hash in the config it says `not checked`. `core::rust_tools`
  holds the step model, the SHA-256 check and the hash function.
- `hybridkit-cli media [plan.json] [media-dir]` lists the boot extra catalog,
  or the extras a plan names with the catalog details and whether each file
  is present in the media folder (default `bootmedia`). It copies and
  downloads nothing. A plan without extras says so.
- `hybridkit-cli multiboot <plan.json> [out-dir]` validates the plan and
  writes `multiboot.txt` with the mode, each source's support-matrix entry,
  the boot extras and the wimboot note. Default folder is `<plan>.multiboot`.
  A plan without a multiboot section exits 3 and writes nothing. It does not
  write a disk or an ISO.
- `hybridkit-cli shell [--open] [folder]` prints the helper folder (default
  the config folder) and, with `--open`, starts `cmd.exe` there. Without
  `--open` it only prints. A missing folder exits 3.
- `hybridkit-cli measure <iso|wim|esd>` probes an image and reports the file
  size, the edition count and the sum of the listed edition sizes. A bad or
  missing file exits 3.
- `hybridkit-cli test` loads the config tree and runs the internal checks
  in `core::selftest`: presets, keep tags, unique Rust tool ids with usable
  installer data, debloat lists, tweak value types, the refusal rules and the
  WinRust hash policy. It prints `ok` or `FAIL` per check and exits 1 if any
  check fails.
- `hybridkit-gui` opens a Windows 10 style window with four tabs:
  `Inspect`, `Wizard`, `Build` and `Tools`, plus a Result area and status bar.
  `Inspect` probes an image. `Wizard` takes the same answers as the CLI
  wizard (target kind, image index, preset, keep tags, debloat groups or
  item ids, Rust profile, boot extras, plan file), makes the plan with the
  same core call, checks it with the same rules and messages, and writes it.
  `Build` reads a plan, checks it, and runs the same build as the CLI: it
  writes the first-boot files and `build-manifest.json` into the build folder
  (default `<plan>.build`), or reports the refusal. `Tools` runs the same
  core calls as the CLI `rust`, `media`, `measure`, `multiboot` and `test`
  commands: it lists Rust tools, previews a plan's Rust install steps without
  running them, lists boot media, measures the image path,
  stages `<plan>.multiboot/multiboot.txt` beside the plan file, and runs the
  internal checks. The GUI has native file and folder pickers and no
  business rules of its own.
- `config/` holds the working config tree. The 12 files that `ConfigRoot`
  expects are all present, parse as JSON, and pass the load rules: no preset
  asks for T5, and every keep tag exists.

## What is missing

- No real Windows ISO, WIM or ESD is in `G:\WINWORK\iso\` yet, so image
  reads are tested only with small synthetic files.
- The WinRust SHA-256 is not known yet. The code holds no hash; add
  `"sha256"` to the `winrust` entry in `config/rust-tools.json` when the
  release hash is known. `rust --install` then checks the local file.
- `build` does not mount a WIM or change an image. It writes the first-boot
  files and the manifest into a folder.
- `rust --install` runs only the `winget` and `cargo` steps. `github` tools
  print a manual download step; nothing is downloaded automatically. The GUI
  shows the install preview and does not run installers.
- `media` and `multiboot` check and stage text files only; they do not copy
  boot media or write a disk or ISO.
- VS2022 BuildTools install through winget failed with exit 1. The portable
  MSVC drop is the working toolchain.

## Next actions

1. Add a real Windows 10 22H2 ISO to `G:\WINWORK\iso\` and run
   `hybridkit-cli info` on it.
2. Put the real WinRust SHA-256 in the `winrust` entry of
   `config/rust-tools.json` before release.
3. Add the remaining real work: mounting and changing images in `build`,
   downloading and staging `github` Rust tools, and writing boot media and
   multiboot disks.
