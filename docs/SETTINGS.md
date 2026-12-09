# Native settings

Provider request concurrency (1–4) affects newly queued pages through a bounded
weighted semaphore. Existing requests complete under their original permit.
The shared engine enforces its connection/provider/media timeouts and provider
cooldowns; custom proxy/timeout controls are explicitly unavailable. Download
concurrency likewise applies to new transfers without restarting the app.

Glass intensity (0–100%) controls the supported translucent-gradient approximation
in AMOLED mode. Zero, Light appearance and Performance Mode use opaque panels.
No unsupported background refraction/blur is claimed. Manual Reduced motion and
Performance Mode disable animations. The application reads Windows'
`SPI_GETCLIENTAREAANIMATION` without modifying it. On GNOME it reads
`org.gnome.desktop.interface enable-animations` through a bounded worker-only
GSettings request. Other desktops explicitly report the automatic reading as
unavailable; manual control remains functional. Reads repeat every 30 seconds or
on request. Motion starts conservatively while the first read is pending, and a
previously known restriction is retained through transient read failures.

Settings are validated before replacing active session values. Invalid input
keeps the previous active values. Persistent writes are serialized, and revision
checks prevent an older write result clearing a newer validation error. Failed
writes keep a visible notice that edited values apply only to the current session.
Private mode remains conservative when either the active policy or visible
control requests privacy. Backup merges temporarily lock search/settings/accounts
until the committed policy is applied; failed merges restore the previous policy.

Export diagnostics writes a new JSON file in application data. It includes the
application/engine/source identity, platform, requested renderer and selected
performance/cache/network limits. Queries, blocked tags, URLs, paths, account
labels, credentials and authentication-service trust are excluded. Export is an
explicit local action; nothing is sent to a diagnostics service.

Licenses opens the actual project GPL text and bundled Noto Sans OFL notice.
It uses the native read-only wrapped text widget, so the complete notice remains
selectable and scrollable within the current window width.
Keyboard help documents supported focus/activation/search keys. The release
dependency SBOM supplies the full dependency inventory. Production Pinterest and
publisher-update trust still require their separately documented configuration.

Hosted `--settings-smoke` exercises valid/invalid settings, persistence, diagnostics
redaction/export, readable license/help panels and an actual zero-glass snapshot.
The browsing fixture also clears the thumbnail cache and waits for fresh visible
previews, proving that retained preview-job suppression does not leave blank cards.

F1 opens shortcut help; Escape closes the active help/licenses/viewer/filter
panel. Ctrl (Cmd on macOS) + 1/2/3/4 opens sources/Hybrid/favorites/settings.
Left/Right navigates viewer images outside text fields, and F11 toggles viewer
full-screen mode. Native fixtures inject supported Slint window key events into
the actual scene; this is not physical-device or screen-reader coverage.

The application owns its Tokio runtime on the main thread; task contexts carry
only a runtime handle. Shutdown cancels owned searches, previews, viewer/cover
fetches, downloads and account work before bounded runtime shutdown. The hosted
close-during-work fixture starts four 30-second synthetic preview waits and must
exit within 12 seconds. Viewer-open revisions also prevent queued next-image
updates reopening a viewer after Escape.

Hosted Linux reduced-motion QA uses an isolated keyfile GSettings backend and
the actual GNOME schema, then verifies frame advancement stays stopped. It does
not claim a full GNOME/KDE desktop-session test. Windows also performs a real
read-only system-policy check. No system animation setting is modified by the app.
