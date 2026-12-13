# Native desktop verification

## Current hosted checkpoints

All builds, tests, formatters, native launches and benchmarks after the owner's
hosted-only instruction run on GitHub Actions. Local operations are source/Git
edits and inspection of downloaded hosted evidence. No task-owned compiler or app
process was active when that instruction took effect.

| Source | Authoritative run | Observed result |
| --- | --- | --- |
| `8853dc6` | [49099076250](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/49099076250) | Full Windows/Linux/audit/secrets/format success: structured synthetic read-only account profile/avatar/board/Pin views, active A/B session-selector reconciliation, native wheel scrolling through custom rails, splash/loading images, actual GIF decoder feeding normal result models, frame advancement, reduced-motion suppression and offscreen release; all existing renderer/X11/Wayland/UIA/recovery/offline/memory/live/benchmark gates retained. This is not live Pinterest authentication or broad endurance/GPU proof |
| `e4fd02ea18ad7dbe4331c5c9698f4f7e6f7b1f4d` | [48764374342](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48764374342) | Full success: preset controller backup/reset/restore and policy gate, 120 viewport changes, owned fresh fixture-directory boundary, corrupt/newer SQLite preservation plus Retry on both platforms, actual Linux offline request/retry and 256 MiB app+Xvfb cgroup; all prior renderer/UIA/live/benchmark gates retained. See ROBUSTNESS.md for exact limits |
| `366d422430a44b7e24ee27f05ec3878e8b263890` | [48638270656](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48638270656) | Full success with Engine `90681c3527c982270c5d6ba9aed0256562ef2100` and Serde/core/derive 1.0.230, exact unrelated lock graph preservation plus hosted locked metadata, schema-2 raw live/benchmark values |
| `b01f90aa215dfd97637c8110197c6a017694089b` | [48632390369](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48632390369) | Full success: 57 Windows / 56 Linux tests, Engine `9b0b30f`, reviewed creator/metadata details and stable-key menus, opaque/modal viewer, fullscreen F11→Escape, live/benchmark schema 2; Windows native menu used targeted Down/Enter to its PID-verified popup HWND (menu UIA pattern unavailable), while the separate main-control UIA workflow passed |
| `2b5241a0102dc7b9dcafe684980288eae8c592d0` | [48561413306](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48561413306) | Full success: 55 Windows / 54 Linux tests, Hybrid provider groups, monogram source badges, collection name/content search/removal and stale-navigation guards, unsafe legacy placeholders, live/benchmark enabled; high-DPI browsing/filter and collection PNGs inspected |
| `ad66139e19c584fc002dc4f583bbaacc09522462` | [48365484925](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48365484925) | Full success: 52 Windows / 51 Linux tests, strict schema/aggregate budgets, image clipboard, covers/history/post images, settings/diagnostics/licenses, delayed startup privacy, keyboard event dispatch, bounded shutdown, system-motion restrictions, Windows software/platform-default/FemtoVG-request font-free launches and UIA, Linux X11/Wayland/Mesa, live workflow and benchmark |
| `50e56e7` | [48063506036](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48063506036) | Full Windows/Ubuntu 22.04 success: startup privacy gate, live workflow, UI Automation, X11/Wayland, embedded fonts, filters, audit/secrets |
| `40226c85915448ee24e669e32750251e824f870c` | [48066314791](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48066314791) | Full success with Engine `2fd98de6bf56b3688ee2c0d33529833809f05cee`, serde_json 1.0.157 and pin-project-lite 0.2.19; live and benchmark inputs enabled |
| `47aa487` | [48067638925](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48067638925) | Full success, 34 native tests, actual synthetic paging/retry/combinations/scrolling fixture on both platforms and Linux 150% layout screenshots; live inputs disabled |
| `d919626` | [48127094036](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48127094036) | Full success including opt-in live/benchmark, stronger queued-preview cancellation/re-request regression and safe page card replacement |

The earlier `40226c8` checkpoint's Windows binary is 30,404,608 bytes, SHA-256
`0af4b7cd140a1436707886daf18db40fa75d773211b1cd477a4b60b48af18931`.
Hosted artifact IDs are Windows `16171390809` (`native-desktop-Windows`) and Linux
`16170674403` (`native-desktop-Linux`); each includes binary/source provenance,
fresh dependency SBOM, notices and screenshots. Later source changes require
their own successful run; these measurements are not automatically attributed to them.

One Windows software-rendered `40226c8` run completed the Openverse `moon`
search/thumbnail/viewer/favorite/collection/permitted-download/backup/history
sequence in 2,230 ms, sampled peak working set 66,306,048 bytes and CPU 312.5 ms.
Internal event-loop readiness was 11 ms, first response 203 ms and first decoded
thumbnail 261 ms. Sampling is every 20 ms; timer settle waits and variable network
latency are included. This is neither first-paint timing nor a hardware-GPU,
frame-rate, endurance or comparative performance claim. Raw JSON is in that run's
Windows artifact, `docs/benchmarks/ci-windows-software.json`.

Checkpoint `b01f90a` produced a 33,310,720-byte Windows binary, SHA-256
`8732c39dbca5d497297411de882931536a8850f54cf333a88850e85dfdd49ee7`.
Its single Windows software run recorded 2,071 ms total workflow, sampled peak
70,569,984 bytes and CPU 359.375 ms. Normalized response/thumbnail bytes/decoded
thumbnail were 111/211/223 ms from submitted search; internal event-loop readiness
was 11 ms from `app::run` entry, excluding OS loader time. This is preserved raw
schema-2 evidence, not a paired-client performance conclusion. Its audit found
zero vulnerabilities, ten maintenance warnings and three newly yanked Serde
1.0.229 package warnings. The final Serde 1.0.230 curation is a separate gate;
this earlier binary is not relabeled with the newer lock.

The startup gate blocks search/history writes, settings and accounts until saved
policy is applied. The deterministic native fixture attempts those actions during
delayed hydration, then verifies saved private mode and empty history. An actual
hosted failure exposed concurrent SQLite initialization returning `database is
locked`; initialization is now serialized and existing-schema connections avoid
repeating WAL/schema writes. Both platforms subsequently passed. Downloads use an
explicit configured directory, reported Downloads, or home `Downloads/Yasomi`;
absence of all three requires choosing a directory rather than the working folder.

The paging fixture is explicitly synthetic. It checks late-source retention,
failed-page retry without requerying peers, previous/next controls, named
combinations, continuation after editing unsubmitted criteria, and viewport-bounded
cards. Downloaded 900×720 and 150% screenshots were inspected: captions remain
visible and filters occupy a dedicated scrolling panel. See
[HYBRID_BROWSING.md](HYBRID_BROWSING.md). Physical-input/screen-reader completeness,
production Pinterest authorization and production signed updates remain unproven.

Hosted audit `47863513718` previously found `RUSTSEC-2026-0649`/`0650` against
serde_json 1.0.154. The hosted resolver patch moved to 1.0.157 and retained its
corrected bindgen/syn edge; the final-engine run's fresh audit passed. Earlier
zero-vulnerability statements below are historical, not clearance for old-lock
binaries. Dependency maintenance warnings remain visible in the audit artifact.

Linux builds use Ubuntu 22.04, software X11/headless Weston Wayland and FemtoVG
with Mesa llvmpipe. No hardware GPU claim is made. Windows UI Automation invokes
only the launched app's PID-verified controls. Workflow inputs `live_smoke=true`
and `benchmark=true` opt into public Openverse requests. No production release is
published by these checks.

New benchmark payload schema 2 separates `search_first_thumbnail_bytes_ms`
(complete cache/network payload before decoding) from the legacy native
`search_first_thumbnail_ms` (decoded/cache-accepted pixels before UI rendering).
The first-response boundary is normalized response readiness before UI delivery,
guarded by query generation and provider epoch. Each raw payload includes
`metric_definitions`; previous timestamps retain their historical definitions.
Only fresh client artifacts with matching boundaries may be compared. None of
these timestamps establish first paint.

The `ad66139` keyboard fixture dispatches native Slint key events and verifies
navigation/help/viewer behavior, including Escape rejecting a queued viewer
reopen. It does not prove every physical keyboard layout. Shutdown starts four
unfinished synthetic preview jobs and requires awaited process exit within
12 seconds; the main thread owns the runtime and applies a bounded shutdown.
Windows system-motion reads and an isolated GNOME keyfile setting both exercise
frame suppression. The GNOME fixture is not a full desktop session. Windows
FemtoVG-request permits fallback; these runners establish compatibility rather
than hardware GPU performance. The corrected license panel was visually checked
at 900×720 from that run's downloaded Linux PNG.

## Historical checkpoints

The dated checks and executable hashes below describe earlier implementations and
the platforms actually exercised then. Later hosted rows above supersede pending
Linux/security statements here; the older binaries retain their original scope.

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

Current hosted Windows/Linux evidence is recorded at the top of this document. Linux X11, headless Wayland, software and Mesa OpenGL compatibility are verified at their cited checkpoints. macOS, hardware GPU utilization, long-duration browsing, full assistive/physical-input behavior, production Pinterest login and signed updates remain unverified. Earlier binary hashes and local measurements above belong only to their historical source commits; do not attribute them to newer releases. Synthetic GUI fixtures and actual opt-in live Openverse workflows are recorded separately.
