# Native client trust boundaries

Saved privacy/provider policy must finish loading before search, history writes, settings changes or account operations become available. Loading failure does not authorize default-policy operation; the UI preserves data and offers retry. Preference persistence snapshots under a short state lock and serializes database writes on workers. Download location resolution prefers an explicit path, then the system Downloads directory, then the user's home Downloads directory; it never falls back to the process working directory.

Result grouping retains all source metadata. Optional perceptual matching only uses already-decoded thumbnails with reviewed reusable rights; matches are labeled visually similar. No original-image hash is inferred from a thumbnail. Favorites, collections and backup validation enforce the engine registry's explicit public-metadata storage policy. The configurable encoded-byte cache is in memory only, with provider policy, TTL, budget and eviction enforced by the engine; disabling it retains the visible decoded working set.

Provider JSON, URLs, media bytes and backup files are untrusted. External links require HTTPS domains without embedded credentials or local-host names. The shared engine validates and pins public DNS addresses on every media redirect. Thumbnail bodies are capped at 8 MiB; larger viewer bodies at 32 MiB. Decoding runs on workers with 64 MiB allocation and 12,000-pixel source-dimension limits. Thumbnail output and the decoded cache are bounded.

Downloads require both a supported provider policy and a recognized reusable license. A forged imported `download_allowed` flag alone is insufficient. Bodies are capped at 100 MiB, declared lengths and raster signatures are checked, and filenames reject paths/device names. Validated bytes are published from a same-directory staging file using a no-overwrite hard link, with duplicate-name suffixes. The filesystem must support hard links. Files are never executed. Cancellation/failure cleans staging files; an abrupt process or OS crash may leave `.yasomi-*.part` files but not an incomplete final image.

Native publication checks cancellation inside its blocking worker immediately
before every no-overwrite hard link, including collision retries. Publication is
the commit boundary: a later cancellation or history-database error preserves the
completed file and its saved receipt. History failures are reported as warnings,
with no failed-transfer retry that could create a duplicate. Pending transfers are
limited to 32 and the in-memory queue retains at most 128 entries, evicting only
terminal entries. Monotonic job IDs keep stale UI callbacks from targeting a
different transfer after pruning. New transfers honor the current 1–4 concurrency
setting using the same weighted permit pool; existing transfers finish normally.

SQLite stores permitted public metadata, non-sensitive preferences, local profile labels and optional search history. Pinterest tokens use Windows Credential Manager, Linux Secret Service or macOS Keychain through the engine. Private boards/Pins stay in memory and clear on navigation, cancellation or account switching. The optional confidential service owns the Pinterest application secret; distributed clients never contain it. Source pages and authorization use the external system browser.

Backups exclude credentials, profile labels, private Pinterest data and authentication-service trust. Imports are bounded to 5 MiB/5000 media records, use typed schemas, validate URLs/providers and merge transactionally without deleting existing media. Existing per-device authentication-service trust is preserved. Preferences exports contain no credential store values.

Networking, storage, filesystem operations and decoding run on Tokio/blocking workers. Search and account operations use cancellation and generation checks to prevent stale updates crossing queries or accounts. GIF/WebP playback has frame, dimension and memory budgets and stops off-view or under reduced-motion/performance preferences.

Native connection persistence and disconnect removal share a worker-only gate. A queued superseded connection cannot save; cancellation during persistence restores the prior vault/label snapshot. Older disconnect work preserves a newer accepted reconnection. UI cancellation remains immediate. The pinned engine also serializes refresh and conditionally replaces only an unchanged existing vault session, preventing late refresh from recreating disconnected credentials. A process crash between vault and SQLite writes cannot be made atomic across these distinct storage services; recovery may require reconnecting an account.

Manual updates use the pinned Installer verifier and a separately provisioned build-time public trust key. Signed metadata is verified before display; this client never downloads or executes release assets. Unconfigured builds disable checks. Production publisher trust and live signed-release validation remain release work.

Dependency audits, native renderer smoke tests, deterministic tests and live API checks are recorded separately. A clean audit does not prove a complete security review. Local data-directory permissions, the OS TLS trust environment and the operating-system credential vault are trusted. Extended low-memory/fuzz testing and clean-platform accessibility remain release work.
