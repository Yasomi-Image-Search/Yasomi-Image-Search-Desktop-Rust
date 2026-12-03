# Native desktop verification

## Signed-update and account-lifecycle follow-up

The client now pins Engine `3a09aecdad8b2847bfdbc9656372db5adafe453a` and Installer update verifier `8a1e0d2edf6d9dca8561940e2f4d07ae426ba818`. Strict Clippy and 23 native tests passed, including a queued connection cancelled before persistence, publisher-key validation, platform-specific update notices and update-channel preference round trips. Software debug navigation/update-unconfigured, presentation and live Openverse workflows passed with awaited exit 0 immediately before the final engine lifecycle pin. A rebuilt release is checked separately below when available.

The manual update checker has no configured production trust anchor or live signed release, so tests do not claim a production update. Pinterest account access still requires approved credentials; no live Pinterest login is claimed. Native cancellation and persistence checks complement the engine's actual Windows vault lifecycle regression.

Linux CI now explicitly builds on Ubuntu 22.04 to avoid requiring the newer glibc from a floating latest runner. Both X11 and headless Weston Wayland paths remain in CI; success and artifact portability require the actual new runner result. Local execution is Windows only.

## Presentation/cache follow-up

The follow-up pins engine `4f19411a8ab3699342ea1dea620402a7ddb653bd`. Twenty deterministic native tests passed, including source identity/attribution, separate provider layouts, and optional rights-gated visual matching with explicit similarity labels. The actual software-rendered Slint offline presentation workflow exited 0 after checking duplicate source selection, attribution, provider tabs, grouped and side-by-side modes, resize and cache disable/clear. Fixtures are explicitly synthetic; this does not establish live API success. The screenshot is `docs/screenshots/presentation-software.png`. Repeated test actions during native shutdown exposed a hang; the test now enters a completed state before quitting and timers are dropped before the UI/context.

Initial commit `38fe64c` passed Windows and Linux X11 CI (run `46880714485`). Headless Weston Wayland and presentation callback jobs have been added to the follow-up workflow; their results require a new runner execution. The benchmark and binary checksum below describe the initial checkpoint, not a rebuilt follow-up artifact.

The rebuilt Windows release passed awaited software presentation/navigation, FemtoVG navigation and the real Openverse live workflow (all exit 0). Its size is 26,311,168 bytes and SHA-256 is `80a84d89ae1316733abf58ec59a1aae6186d198205e0243584243a7fa7bca8ce`. Updated native screenshots were inspected; the previous decorative sidebar glyphs have been replaced with plain labels. Strict Clippy and all 20 tests passed. The refreshed audit reports zero vulnerabilities, retaining upstream maintenance warnings, and the CycloneDX SBOM includes the pinned engine.

One measured software release run is recorded in `docs/benchmarks/windows-presentation-software.json`: OS window handle 136 ms, event-loop readiness 11 ms, first response 51 ms, first thumbnail 82 ms, complete workflow 1,966 ms, sampled peak working set 62,312,448 bytes and process CPU 359.375 ms for 20 results. The same sampling/network/first-paint limitations as the initial measurement apply. These two runs do not establish a performance trend.

## Initial checkpoint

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
