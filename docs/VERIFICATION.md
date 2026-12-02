# Native desktop verification

Verified locally on Windows with Rust 1.99.1 / MSVC and Slint 1.19.1, December 2, 2026. The engine is pinned to `3cc01b7265d2f549ad897d306d5ad69ec7985d0b`. These results describe the current development implementation, not a production release.

| Check | Actual result |
| --- | --- |
| `cargo fmt --all --check` | Passed |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed |
| `cargo test --locked` | 17 tests passed, zero failed |
| `cargo build --locked --release` | Passed; Windows x86-64 executable 25,545,728 bytes |
| Software renderer `--smoke-test` | Real native window, navigation, provider model, resize and snapshot; awaited process exit 0 |
| FemtoVG renderer `--smoke-test` | Real native window, same checks and snapshot; awaited process exit 0 |
| Software renderer `--live-smoke` | Real Openverse `moon` search, visible thumbnail, viewer, favorite, collection, permitted download, backup export/merge and local history; awaited process exit 0 |
| RustSec audit | Zero known vulnerabilities; upstream maintenance warnings remain |
| CycloneDX | Full dependency SBOM generated as `yasomi-desktop-dependencies.json`, specification 1.6 |

The renderer screenshots in `docs/screenshots/home-software.png` and `home-gpu.png` were inspected for readable text, layout and clipping. The live screenshot is `openverse-live.png`. Some decorative Unicode glyphs differ between renderers; text labels remain usable. Slint snapshots and programmatic callbacks do not prove complete assistive-technology or physical-input coverage.

The awaited smoke tests fixed an actual startup race: queued provider-model initialization could run after the timer when GPU initialization was slow. The initial model is now set synchronously on the UI thread, with subsequent worker updates dispatched through supported Slint event-loop APIs. Windows GUI-subsystem binaries must be launched with an awaited process and their actual exit code checked; plain PowerShell invocation is insufficient evidence of completion.

## Measured workload

`tools/benchmark.ps1` ran one software-rendered release workload using the public Openverse `moon` API. It includes the live sequence above, not just network latency. Exact machine-readable evidence is in `docs/benchmarks/windows-software.json` and the matching `.application.json`.

| Metric | Measurement |
| --- | ---: |
| OS window handle became available | 163 ms |
| Slint event-loop readiness measured internally | 49 ms |
| First provider response | 108 ms |
| First decoded thumbnail | 152 ms |
| Complete live workflow | 2,075 ms |
| Sampled peak working set | 52,146,176 bytes |
| Sampled process CPU time | 578.125 ms |
| Search result count | 20 |

This is one local run with variable network/cache conditions. Memory and CPU were sampled every 20 ms. Event-loop readiness and a window handle are not first-paint timings. No GPU-memory, scrolling-frame-rate, low-end-hardware or extended-browsing performance claim is made. A Flutter comparison must use the same workload and measurement scope.

## Distribution evidence and limits

The verified executable SHA-256 is `edf77a470c0ebac67a95defa2c367322630ee3b1ad9f302aefcd5f3926d7527e`. It imports Windows system DLLs, the Universal CRT and `VCRUNTIME140.dll`; clean-machine packaging must satisfy the Microsoft Visual C++ runtime prerequisite. Application resources are embedded, so no separate web assets or frontend runtime are required. Final bundles belong to the Installer repository.

The audit evidence is `docs/benchmarks/dependency-audit.json`. Maintenance warnings include bincode, chrono, pin-utils, ttf-parser, zbus_names, zvariant and zvariant_derive, including multiple dependency versions. They are reported rather than suppressed. A dependency SBOM is not a substitute for reviewing every applicable license notice before distribution.

Linux CI is configured for Xvfb software rendering; its results are only verified after the first commit runs remotely. Linux Wayland, macOS, offline/low-memory endurance, full keyboard/screen-reader behavior, production Pinterest login and signed updates remain unverified. No credentials or fabricated provider results were used.
