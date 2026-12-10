# Local suggestions and post images

## Provider groups and saved-item organization

Hybrid Search options apply a registered provider category to the enabled native
provider set for the next submitted search. The enabled count updates immediately.
Categories without a usable native adapter explicitly remain unavailable; choosing
GIFs or Photography does not silently enable unrelated image providers. Reported
media-type filters are separate from provider categories. Source cards use original
three-letter monogram badges without external icon requests.

Collections can be searched by name, and a collection's search field filters
stored title, creator, tags and reviewed public metadata values on this device.
Favorites use the same value search rather than matching JSON field names. No
provider request is made. Late collection reads cannot reopen a page after
navigation. Removing an item also clears its explicit cover reference atomically;
the next remaining item becomes the fallback cover. Stored unsafe legacy records
are projected as removable placeholders with no URL, credential payload or image
fetch. Their raw stored data is preserved, and backup export still rejects it.

## Result actions and reported metadata

Right-clicking a result, its More actions button, or the Menu key on a focused
card opens Slint's native context-menu API. Actions carry a copied media key and
query generation rather than an index that can point at another result after
reordering. Removed records and earlier generations are rejected. Saving,
source links, clipboard URLs and permitted originals reuse the existing controls'
validation. An absent original is never relabeled as a downloadable preview.

The viewer displays bounded reported dimensions, format/type/rating, file size,
publication, tags and description, plus reviewed provider fields such as artwork
dates or NASA publisher center. Unknown fields and arbitrary nested JSON are
never dumped. Missing values are not inferred. A separate Creator action opens
only a reported public HTTPS creator URL that passes the library's URL checks.

The context-menu implementation follows the
[Slint ContextMenuArea contract](https://docs.slint.dev/latest/docs/slint/reference/window/contextmenuarea/).
Hosted fixture results belong in VERIFICATION.md; source implementation alone is
not a claim of physical keyboard or complete assistive-technology coverage.

## Permitted image clipboard

Copy image is enabled only for the same reviewed provider/reusable-license policy
as permitted downloads. It copies decoded static RGBA pixels for the selected
post image, at most 2400 pixels per side, after the normal 32 MiB transfer and
64 MiB decoder limits. It does not copy prohibited provider content or represent
animated playback as an animated clipboard payload. Closing/changing the viewer
cancels a pending copy. Only one image-copy decode may run at a time.

A bounded, dedicated clipboard worker serializes text/image writes and retains
the OS owner for the application lifetime; immediately dropping the owner can
lose Linux clipboard data. The owner is explicitly released at shutdown. X11
and Windows are exercised with an independent reader of this app's synthetic
2×2 image in the hosted library fixture. Wayland support requires compositor
data-control support; unavailable/occupied clipboards show a visible error, and
no Wayland clipboard success is inferred from the X11 test.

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
