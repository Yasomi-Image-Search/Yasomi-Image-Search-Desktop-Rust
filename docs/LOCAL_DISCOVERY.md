# Local suggestions and post images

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
