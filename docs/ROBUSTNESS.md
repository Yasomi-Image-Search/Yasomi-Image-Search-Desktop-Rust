# Native robustness evidence

All execution is on GitHub Actions. A build or unit test is not a substitute for
the corresponding controller, graphical or resource-limited workflow. Every check
below passed in [run 48764374342](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Desktop-Rust/actions/runs/48764374342)
at `e4fd02ea18ad7dbe4331c5c9698f4f7e6f7b1f4d`, now integrated to main. That run also
passed all existing Windows/Linux unit, lint, release, renderer, live/benchmark,
audit and secret checks with curated Engine906 / Serde230.

| Check | Concrete assertion and scope |
| --- | --- |
| `--browsing-smoke` on Windows/Linux | Four explicitly synthetic providers retain 240 bounded page records; a late source survives; failed page 2 retries page 2 without requerying peers; unsubmitted text/settings do not replace committed criteria; previous/next work; 120 viewport changes retain fewer than 60 cards/preview tickets and at most 64 cached thumbnails under the fixture's default budget; cache clear permits visible re-request |
| Preset continuity in the same controller | Save/use the four-source combination, export through the real backup callback, reset through Settings, restore through the real merge callback, reject search while restored policy is loading, verify restored names/provider set, then delete the combination |
| `--corrupt-store-smoke` on Windows/Linux | Seed an isolated invalid SQLite file, verify failed startup locks search/settings/accounts and preserves every original byte, then simulate explicit user recovery by retaining that file and invoking Retry; successful new startup has no pre-policy history writes |
| `--future-store-smoke` on Windows/Linux | The same controller flow with a real SQLite database containing a sentinel and `user_version=999`; the client must not downgrade, rewrite or discard it |
| `--offline-smoke` in a Linux network namespace | No external network route is available to the app process. A real Openverse engine request produces a visible source failure and page-1 retry; editing unsubmitted criteria does not change the committed query. No fake response is substituted; private history remains empty |
| Browsing under a Linux cgroup | Require cgroup v2 memory support; constrain the app and Xvfb together to 256 MiB with no swap, then run the synthetic scrolling/preset controller. This is a configured process-group limit, not a sampled peak-memory figure or a physical low-end-machine benchmark |

All fixture modes allocate a fresh temporary directory with exclusive creation,
an owner-PID marker, and Unix mode 0700. Fault injection checks that marker before
writing, even when the released executable is invoked outside CI; it cannot fall
back to the normal user-data directory. A dedicated test checks distinct owned
directories, marker/permissions and existing-data preservation. The seeded
database fixtures refuse to overwrite an existing file and retain original bytes during
recovery. Normal startup does not automatically rename or delete unreadable data.
The offline namespace and memory scope affect only hosted test processes; no host
network configuration or developer-machine resource setting is changed.

Existing deterministic coverage remains independently useful:

- `browsing::tests::late_provider_keeps_its_page_after_fast_sources_fill_old_global_cap`
  and `failed_page_retry_preserves_other_sources_and_rejects_late_completion`.
- `preview_jobs::tests::cancelled_old_job_cannot_publish_or_suppress_rerequest`
  and `obsolete_waiter_releases_without_waiting_for_a_decode_slot`.
- `storage::tests::malicious_media_fields_never_reach_library_or_export_and_legacy_public_records_survive`,
  `repeated_valid_imports_cannot_exceed_aggregate_record_budget_or_break_cover_references`,
  `aggregate_byte_budget_and_conflicting_attribution_reject_atomically`,
  `backup_merge_preserves_data_and_never_restores_trust_or_credentials`,
  and `newer_database_is_never_downgraded`.
- `app::tests::thumbnail_rejects_untrusted_non_images` and
  `thumbnail_is_bounded` exercise decoder validation separately from GUI memory use.

These checks do not establish exhaustive corrupt-file recovery, universal OOM
survival, a Windows enforced-memory-limit pass, hardware GPU memory usage,
frame-rate guarantees or multi-hour browsing endurance. Source/provider rights,
private storage and cache policies remain enforced in the normal controllers.
