# Native desktop verification

## December 7 dependency advisory follow-up

Hosted audit run `47863513718` found newly published `RUSTSEC-2026-0649` and `RUSTSEC-2026-0650` against locked serde_json 1.0.154. Earlier zero-vulnerability audit results below are historical and do not clear that lockfile. Hosted lock-refresh run `47865246780` generated a source patch resolving serde_json to 1.0.157, and the client minimum is now 1.0.157. The patch also retains the resolver's corrected bindgen/syn dependency edge. A fresh complete hosted audit/build/runtime run is required before calling the patched candidate security-green.

## Remote verification and local filters

Hosted run `47515542362` for `016977f` passed all Windows checks, including the 26 tests, real UI Automation, native filter callbacks, embedded fonts/light mode, live Openverse workflow and benchmark. Ubuntu 22.04 passed tests/build, native filters, X11, headless Wayland and FemtoVG with Mesa; its opt-in live test exposed an overwritten temporary download directory and missing XDG Downloads fallback. The follow-up fixes are verified separately on a feature branch; the failed Linux live check is not reported as success.

The one hosted Windows benchmark completed in 1,968 ms, with sampled peak working set 76,742,656 bytes and CPU 500 ms. Internal event-loop readiness was 14 ms, first response 78 ms and first decoded thumbnail 140 ms. This is one hosted-runner observation, not a local-PC or hardware-GPU benchmark and not a performance trend. Its JSON and provenance belong to the Windows artifact from that run.

The startup follow-up blocks effectful controls, search/history, saved-setting writes and account operations until saved policy is applied. Loading failures preserve data and leave operations locked with retry/data-folder recovery. A controlled delayed-hydration native fixture attempts search/settings/account actions while defaults are visible, then releases the load and verifies saved private mode and empty history. Live smoke overrides are applied after hydration, with an explicit temporary-download-path assertion. Linux without XDG Downloads falls back only to the user's home `Downloads/Yasomi`; an unavailable home/download location requires an explicit Settings path.

Following the owner's request, subsequent builds, tests, native launches and benchmarks run in GitHub Actions. No task-owned native/compiler process was active at the switch. Earlier measurements and executable checksums below remain historical checkpoints; they do not describe the current unverified remote build.

The next revision pins Engine `df3063c609d79ef7c9ad38ea12c0d9159cbb330e` and wires its local metadata filters and newest-reported-day ordering into Slint. Twenty-six local tests passed before the switch, including numeric input validation and source-preserving filter/ordering/tab constraints. The final control-label edits and expanded native filter workflow require the remote run. That synthetic workflow rejects invalid size/calendar inputs, applies creator/license criteria, verifies an empty provider tab, preserves a provider page cursor and clears filters; it does not claim a live API result.

The remote workflow builds on Windows and Ubuntu 22.04, exercises software rendering and X11/headless Weston Wayland, verifies embedded fonts/light theme and uses actual Windows UI Automation actions. Linux FemtoVG compatibility uses Mesa llvmpipe, so no hardware GPU-utilization claim is made. Workflow dispatch inputs `live_smoke=true` and `benchmark=true` opt into public Openverse requests and measured Windows results. Outputs include screenshots, binary provenance/checksums, a dependency SBOM, runtime linkage and audit evidence. All new remote results remain pending until their run succeeds.

## Accessibility and embedded-font follow-up

Native Slint accessibility support is enabled. Custom controls/cards now expose roles, meaningful labels, enabled state and default assistive actions, with visible keyboard focus. A process-scoped Windows UI Automation regression invoked actual `InvokePattern` actions on navigation buttons, a provider card, a synthetic media card and its viewer close control; it verified the favorite's meaningful label and the app's expected navigation before awaiting exit 0. No live provider call is represented by that synthetic fixture. The script is `tools/accessibility-smoke.ps1`; it inspects only its launched window and verifies ownership by PID.

The software and FemtoVG renderers passed actual `--smoke-test --no-system-fonts` runs using embedded Noto Sans; light appearance with a white custom accent also passed and the resulting screenshots were inspected. That inspection found and fixed light-mode standard widgets and hero text inheriting unreadable colors. Primary buttons use the requested default #7C3AED; custom accents choose black/white text by relative luminance, with 4,096 RGB samples verified at contrast >= 4.5:1. Font provenance and the full OFL license are in `assets/fonts`.

All 24 native tests passed. The Windows release built successfully; actual release UI Automation, font-free software/light and GPU navigation, presentation, and live Openverse search/viewer/favorite/collection/permitted download/backup/history workflows all exited 0. This release is 29,777,408 bytes, SHA-256 `e3a509234c67f26a059a231bdb8ac12e355daaf07d8ae58becd1beeb2b7041ff`. Updated audit evidence reports zero vulnerabilities, retaining upstream maintenance warnings; the dependency SBOM includes accessibility dependencies. These checks do not establish complete screen-reader, input-device, script/glyph or Linux assistive-technology coverage. The updated Ubuntu 22.04 and font-free CI jobs require their own runner results.

## Signed-update and account-lifecycle follow-up

The client now pins Engine `3a09aecdad8b2847bfdbc9656372db5adafe453a` and Installer update verifier `8a1e0d2edf6d9dca8561940e2f4d07ae426ba818`. Strict Clippy and 23 native tests passed, including a queued connection cancelled before persistence, publisher-key validation, platform-specific update notices and update-channel preference round trips. Software debug navigation/update-unconfigured, presentation and live Openverse workflows passed with awaited exit 0 immediately before the final engine lifecycle pin. A rebuilt release is checked separately below when available.

The manual update checker has no configured production trust anchor or live signed release, so tests do not claim a production update. Pinterest account access still requires approved credentials; no live Pinterest login is claimed. Native cancellation and persistence checks complement the engine's actual Windows vault lifecycle regression.

Checkpoint `7cf4a10` produced a 26,924,032-byte Windows release, SHA-256 `f3b3280dace5f5ea57d21148074fc6f10574a1237b816c9eed845b9c17fe8e75`. Actual awaited release software update/navigation, presentation, live Openverse and FemtoVG navigation all exited 0. The preserved local binary is `target/checkpoints/7cf4a10/yasomi-desktop.exe`; the following font/accessibility work is a separate artifact.

Linux CI now explicitly builds on Ubuntu 22.04 to avoid requiring the newer glibc from a floating latest runner. Both X11 and headless Weston Wayland paths remain in CI; success and artifact portability require the actual new runner result. Local execution is Windows only.

## Presentation/cache follow-up

The follow-up pins engine `4f19411a8ab3699342ea1dea620402a7ddb653bd`. Twenty deterministic native tests passed, including source identity/attribution, separate provider layouts, and optional rights-gated visual matching with explicit similarity labels. The actual software-rendered Slint offline presentation workflow exited 0 after checking duplicate source selection, attribution, provider tabs, grouped and side-by-side modes, resize and cache disable/clear. Fixtures are explicitly synthetic; this does not establish live API success. The screenshot is `docs/screenshots/presentation-software.png`. Repeated test actions during native shutdown exposed a hang; the test now enters a completed state before quitting and timers are dropped before the UI/context.

Initial commit `38fe64c` passed Windows and Linux X11 CI (run `46880714485`). Headless Weston Wayland and presentation callback jobs have been added to the follow-up workflow; their results require a new runner execution. The benchmark and binary checksum below describe the initial checkpoint, not a rebuilt follow-up artifact.

The pushed formatting correction `407c9b8` passed every job in run `47194468090`, including Windows native callbacks and actual Linux X11 and headless Weston Wayland rendering, audit and secret scan. That run used the then-current `ubuntu-latest`; the newer explicit Ubuntu 22.04 baseline requires its own CI result.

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
