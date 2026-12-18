# Privacy Notice

`WinPERust` and `HybridKit` are offline-first local desktop and CLI engineering tools written in Rust.

- **No telemetry or analytics:** Neither workspace contains analytics SDKs, crash telemetry reporters, account logins, or background phoning-home services.
- **Local storage only:** Plans (`*.json`), staged PowerShell scripts, manifests (`pe-build-manifest.json`, `build-manifest.json`), and cached archives stay strictly inside the local output/cache folder chosen by the user.
- **User-triggered outbound requests:** The only network endpoints referenced in generated scripts are the official public GitHub Releases API (`https://api.github.com/repos/<owner>/<repo>/releases/latest`) and asset download URLs when you run `fetch-github-tools.ps1` on the host during build preparation. An `-OfflineOnly` flag disables all network calls when using pre-cached archives. Nothing is downloaded after WinPE boots.
