# Native settings

Provider request concurrency (1–4) affects newly queued pages through a bounded
weighted semaphore. Existing requests complete under their original permit.
The shared engine enforces its connection/provider/media timeouts and provider
cooldowns; custom proxy/timeout controls are explicitly unavailable. Download
concurrency likewise applies to new transfers without restarting the app.

Glass intensity (0–100%) controls the supported translucent-gradient approximation
in AMOLED mode. Zero, Light appearance and Performance Mode use opaque panels.
No unsupported background refraction/blur is claimed. Manual Reduced motion and
Performance Mode disable animations; system preference discovery is a separate
platform capability, not inferred from that checkbox.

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
Keyboard help documents supported focus/activation/search keys. The release
dependency SBOM supplies the full dependency inventory. Production Pinterest and
publisher-update trust still require their separately documented configuration.

Hosted `--settings-smoke` exercises valid/invalid settings, persistence, diagnostics
redaction/export, readable license/help panels and an actual zero-glass snapshot.
The browsing fixture also clears the thumbnail cache and waits for fresh visible
previews, proving that retained preview-job suppression does not leave blank cards.
