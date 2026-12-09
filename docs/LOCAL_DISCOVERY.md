# Local suggestions and post images

## Collection covers

Collections show bounded pages of twelve cards with creator/license details and
small cover previews. The first stored item is the default cover. Add a permitted
public item to a collection, then use **Use as cover** in its viewer to choose it
explicitly. A cover must belong to that collection. Rename preserves the choice.
Only the current twelve cover previews are requested, with bounded decode slots
and cancellation when navigating or changing collection pages; bytes use the
engine's reviewed provider-cache policies and remain in memory.

Schema version 2 adds an indexed cover reference with cascading foreign keys;
existing schema-1 items are preserved. Metadata backup version 2 includes cover
keys, verifies their membership and merges without overwriting an existing local
choice. Legacy version-1 backups remain importable; older clients may reject the
new version rather than silently dropping covers. The hosted library fixture
drives add/select-cover/rename and actual card rendering with synthetic image
pixels. Separate storage tests cover migration and backup preservation.

Every library addition, rename, cover update, preference save and backup merge
validates the complete resulting export before its SQLite transaction commits.
The aggregate limits are 5 MiB, 500 collections and 5000 media occurrences across
favorites and collection items, including complete attribution/source metadata.
Repeated individually valid imports cannot exceed them. Conflicting metadata for
the same saved key is rejected atomically instead of silently dropping incoming
attribution. Existing data and cover references survive rejection. Removing a
favorite remains possible when recovering an older oversized library.

Library records use a reviewed public schema, not arbitrary transport JSON.
Standard dimensions/type/date/creator/source/license/attribution/tag fields have
explicit type and size limits. Provider metadata permits only the fields emitted
by reviewed native normalizers, including Met `additional_images`; unsupported
fields or nested credential-shaped structures are rejected before writes and
again on import/export. Each record is capped at 256 KiB (description 64 KiB,
attribution 16 KiB, at most 512 bounded tags and 128 gallery links). Rejection is
atomic and never silently strips attribution. Existing unsafe legacy records
block export until removed rather than being copied into a new backup.

## Search and post navigation

While typing at least two characters in a native search screen, Yasomi can show
up to six matches from permitted local search history after a short debounce.
It does not contact a suggestion service. Selecting a suggestion fills the field;
Search remains the explicit submit action. Suggestions are empty while saved
preferences are loading or failed, during private mode, on other screens, and
when the query changes. Request revisions reject late local reads. Clearing local
history removes its suggestions as well.

The Met's official object response exposes `additionalImages`; the pinned shared
adapter preserves this as normalized `metadata.additional_images`. The viewer
offers previous/next post-image controls only for this reviewed public-domain
metadata, with at most 32 additional URLs. It validates links and uses the same
bounded, redirect-checked image transport. It does not infer a gallery by scraping
source pages or invent a multi-image API for other providers. A source change,
post-image change or close cancels the previous viewer fetch; revisions reject
late decoded output. Copy image URL and permitted Download use the selected post
image, preserving the original media's source and licensing information.

Hosted `--library-smoke` uses isolated local history and explicitly synthetic Met
metadata. It checks private-mode suppression, stale-query rejection, filling a
suggestion without submitting, three-image navigation and viewer cancellation.
That fixture does not establish a live Met request. Existing opt-in Openverse
workflows continue to verify live search and permitted downloads separately.
