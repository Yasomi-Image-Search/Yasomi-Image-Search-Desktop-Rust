# Yasomi · Native desktop

The lightweight flagship Yasomi client uses **Rust and Slint exclusively** for its interface. Native workers call the shared Rust engine directly; basic searches need neither a local server nor a Yasomi account. AMOLED black, purple accents and layered panels have an opaque software-rendering fallback.

## Build and launch

Use Rust 1.95 or newer (locally tested with Rust 1.99.1) and a native C++ linker. Windows requires Visual Studio C++ Build Tools. Linux requires fontconfig, X11/Wayland, xkbcommon, OpenGL and Secret Service development libraries; the workflow lists Ubuntu packages.

```sh
cargo run --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

The engine is pinned to a tested Git revision. A sibling checkout is optional; [.cargo/config.example.toml](.cargo/config.example.toml) documents a temporary local override. Do not commit machine-specific paths. The executable is `target/release/yasomi-desktop` (`.exe` on Windows). Intermediate binaries belong here; final packages belong exclusively to the [Installer repository](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Installer).

Set `SLINT_BACKEND=winit-software` for CPU rendering or `SLINT_BACKEND=winit-femtovg` for GPU rendering. The interface contains no JavaScript frontend. One screen is a web view: on Windows, Pinterest search shows Pinterest's own page through the system's WebView2 in a private session, so its cookies and sign-in are not kept. Linux opens that page in the default browser.

The executable embeds Noto Sans with its [OFL license](assets/fonts/OFL.txt) to work on systems without installed fonts. Preserve the font notice when packaging. Additional script coverage can use system fonts. Native accessibility support is compiled in; custom controls expose labels, activation actions and visible keyboard focus. `tools/accessibility-smoke.ps1` exercises actual Windows UI Automation against only the app it launches.

## Current workflows

- The provider directory is the default screen. Providers have category/status information and independent screens. Pin, favorite, hide and reorder sources, or choose which participate in Hybrid Search. Unsupported native providers open their official website externally.
- Single-provider and concurrent Hybrid Search use the engine's actual API adapters, independent page cursors, progressive results, cancellation and generation guards. Safe-rated content is the default; unrated archival content stays hidden until explicitly enabled. Excluded tags are persisted locally.
- The shortest-column masonry grid instantiates only viewport-adjacent cards. Decoded thumbnails are bounded and cached in memory. Responsive columns respect the available width. Scrolling near the bottom requests another provider page; a manual control is also available.
- The viewer loads bounded larger media on workers, preserves creator/license/source information, and supports zoom, pan through scrollbars, fullscreen, previous/next navigation, source/image URL clipboard actions and local collection saving.
- Native GIF and animated WebP decoding uses explicit frame playback with pause controls. Playback is limited to 120 frames, 32 MiB decoded frame storage and 2048-pixel dimensions. Hidden viewers release playback, and Performance Mode/reduced motion stop animation.
- SQLite favorites are searchable. Collections support create, rename, add and open. Local history is searchable; private browsing stops new history writes. A typed JSON backup exports and merges permitted favorite/collection metadata and non-sensitive preferences, preserving existing records. Accounts, tokens, private Pinterest content and authentication-service trust are excluded.
- The managed download queue has bounded concurrency, progress, cancellation, retry, configurable directory/templates, provider organization, collision handling and history. Only recognized reusable licenses on permitted providers authorize downloads. Staging and no-overwrite publication preserve existing files; downloads are never executed.
- Appearance, accent, maximum columns, safe filtering, blocklists, private browsing, reduced motion, Performance Mode and download preferences persist and affect behavior. Preferences can be exported/reset without deleting favorites or account credentials.
- The read-only Pinterest Account Manager connects through an optional trusted confidential OAuth service in the external system browser, stores sessions in the OS vault, switches isolated accounts, refreshes authorization, requests accessible boards/Pins, filters the loaded page and disconnects with confirmation. An approved application and deployed service are still required; no live Pinterest login is claimed. See the [engine setup](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Engine/blob/main/docs/PINTEREST.md).

## Verification

CI builds on Windows and Ubuntu 22.04 and checks native X11/Wayland, embedded fonts, metadata-filter callbacks and Windows UI Automation. FemtoVG compatibility uses Mesa llvmpipe on the Linux runner; it is not a hardware GPU benchmark. Manual workflow dispatch offers separate opt-in real Openverse workflows and a Windows benchmark. Artifacts retain screenshots, source revision, checksums, runtime dependencies, audit output and a generated SBOM. Final packaging remains in Installer.

Settings includes manual stable/prerelease update checks using the Installer's signed metadata verifier. An authenticated publisher public key must be provisioned at build time; unconfigured builds say so and disable checks. Release notes preserve package signing status and no package is silently executed. See [update configuration](docs/UPDATES.md).

Balanced, local-relevance and provider-order controls feed source-preserving exact duplicate groups. Optional thumbnail similarity is restricted to permitted rights and labeled visually similar. Unified masonry, grouped sections, horizontal side-by-side sections and provider tabs retain every source attribution in the viewer. The in-memory encoded-thumbnail cache has working budget, expiry, disable and clear controls; provider restrictions remain enforced.

The Metadata filters panel applies reported size, orientation, aspect, format/type, reusable-license, creator and publication-day criteria to already-fetched records. Unknown values do not match an active constraint. Newest reported day keeps unknown dates last. The UI distinguishes displayed groups from fetched source records, and provider pagination remains available independently. A matching duplicate source becomes the representative while every source attribution remains available. These are local predicates, not additional provider-side search capabilities.

Deterministic tests cover native image decoding, animation frames, layout bounds, migration preservation, account-content formatting, download path/policy boundaries, typed preferences and transactional backup merging. Native smoke modes use isolated temporary data, not the user's normal database.

```sh
# Opens a real native window, checks navigation/resizing and exits.
yasomi-desktop --smoke-test --snapshot home.png
# Offline synthetic metadata: source attribution/switching, provider tabs,
# grouped/side-by-side layouts, resize and cache controls.
yasomi-desktop --presentation-smoke --snapshot presentation.png
# Opt-in network workflow: Openverse search, thumbnail/viewer, favorite,
# collection, permitted download, backup/restore and searchable history.
yasomi-desktop --live-smoke --snapshot search.png --metrics metrics.json
```

On Windows, `tools/benchmark.ps1` runs the live workload and samples working set/CPU. [docs/VERIFICATION.md](docs/VERIFICATION.md) records actual commands, results, limitations and the measurements' scope. Offline tests do not establish live API availability. Screenshots in `docs/screenshots` come from the real Slint application.

## Remaining work

This is an active development build. Each provider retains one bounded, independently browsable page; slow sources are preserved and failed pages can be retried independently. Local metadata filters, collection covers, permitted pixel clipboard, settings/diagnostics and OS reduced-motion controls have hosted controller evidence. See [verification](docs/VERIFICATION.md) and [robustness limits](docs/ROBUSTNESS.md) for exact source/run attribution. Production Pinterest access/write scopes and publisher update trust/signing remain unconfigured. macOS, physical GPU utilization, long-duration browsing and complete assistive/input-device coverage remain unverified. Linux X11 and headless Wayland are tested on Actions. The original tray asset is supplied; this build does not install a tray-resident process.

The [provider matrix](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Engine/blob/main/PROVIDERS.md) distinguishes working adapters, browser access, credentials and approval. Artwork remains its creators' property. Project code is GPL-3.0-or-later; Slint is used under its GPLv3 option. Preserve the GPL and dependency notices when distributing builds.
