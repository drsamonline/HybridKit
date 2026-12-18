# Security Policy

## Reporting a Vulnerability

If you discover a security or safety issue (such as unsafe disk targeting, WIM strip regressions that damage offline volumes, or supply-chain hash verification gaps), please report it privately before public disclosure via the project author contact at [https://drsamonline.github.com](https://drsamonline.github.com) or by opening a private security advisory on GitHub.

## Built-In Safety Guarantees

- **Non-destructive staging:** `winpe-cli`, `hybridkit-cli`, and the generated build scripts copy source WIM/ESD images to a separate working directory and never mutate the source ISO directly.
- **Removable-only USB guard:** `usb-split-layout.ps1` refuses execution unless `BusType == 'USB'` and both `IsBoot` and `IsSystem` are false.
- **PE32+ architecture & SHA-256 verification:** `fetch-github-tools.ps1` logs SHA-256 hashes on host download and refuses 32-bit x86 binaries when `strip_wow64` is enabled.
- **Protected recovery primitives:** Core WinPE boot binaries (`ulib.dll.mui`, `\Boot\Fonts\*`), input drivers (`Keyboard`, `Mouse`, `HIDClass`), storage drivers, and `LAN`/`WLAN`/`WAN`/`RNDIS` networking classes are enforced by invariant tests (`winpe-cli test`).
