# Independent provider browsing

Each submitted search commits its query, safe-rating setting and excluded tags.
Editing the text or settings does not change the request used by next/previous
pages or retries. Submit Search to start a new session. Local metadata filters
continue to operate on fetched records without changing that request.

The client retains one current page for each participating native provider, with
at most 60 unique records per source (current adapters request at most 50).
A late source gets its own page even after faster sources have filled theirs.
There is no global first-arrival record limit. The shared protocol accepts page
numbers 1–500; provider-supplied cursors determine available pages within it. Decoded
previews and instantiated cards remain bounded to the viewport/cache budget.

Open **Source pages / retry** to select a provider and fetch its previous or next
page. Previous pages are fetched again, rather than retained indefinitely.
**Retry failed page** repeats the failed page number using the committed request;
it preserves the last successful page and cursors of every other provider.
New queries cancel the old session. Per-provider request epochs reject late
completions. Replacing a page closes its viewer and invalidates old card indices.

**Search options** contains named combinations: Save enabled records the currently
enabled native search providers; Use changes the next submitted Hybrid search;
Delete removes the saved combination. Names are limited to 64 bytes, at most 32
combinations may be stored, and duplicate/unavailable IDs are rejected. Typed
preferences and existing metadata backups include these combinations; resetting
preferences clears them.

Preview jobs have a separate cancellation token and epoch per media key. Leaving
the viewport cancels queued or fetching jobs, including semaphore waits. Returning
starts a fresh job, and an obsolete completion cannot publish into it. Failed jobs
remain suppressed only while visible, avoiding repeated error requests. An already
running blocking image decoder finishes within the existing byte/dimension limits;
its output is discarded when cancelled.

Secondary controls are collapsed by default. Metadata filters use a dedicated
scrolling panel with a Close filters action, instead of squeezing the results into
a narrow strip. Native hosted fixtures exercise 900×720 layout and 150% scaling.

Validation is performed only on GitHub Actions. The `--browsing-smoke` mode uses
explicitly synthetic records and delayed previews, never a fake live-provider
success. It drives the actual callbacks through late responses, a page-2 outage,
independent retry, previous/next navigation, combinations, edited query/criteria
and rapid scrolling. Its results must be checked in the associated run; separate
opt-in live Openverse workflows exercise real search and permitted downloads.
