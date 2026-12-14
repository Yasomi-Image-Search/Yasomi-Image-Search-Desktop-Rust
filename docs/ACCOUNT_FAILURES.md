# Native account failure boundary

Account requests retain a committed account, operation, board and bookmark. Next-page and retry attempts leave the last successful page visible. Retry reissues that snapshot even when the board text is edited; a new Saved Pins request explicitly submits the edited field. Rate-limit delays use a monotonic local deadline, and the shared Engine also preserves its process-wide authenticated cooldown across client reloads.

Confirmed HTTP 401/403 or unavailable stored authorization clears private cards/avatar and requires reconnection rather than a blind retry. Transport/server failures retain the previous successful page. Raw error bodies, token strings and credential-store details are not rendered. Filters affect the currently loaded private page without replacing an error notice.

Profile/avatar work has its own account-scope epoch and cancellation token. Content pagination does not discard an in-flight authorized avatar. Changing accounts, disconnecting, clearing the private view or losing authorization invalidates that scope so a late image cannot paint over the next account. A newly connected profile is displayed only after the OS-vault/local-label commit succeeds.

The Engine dependency is pinned to `c5dc8e1caab4ac143f0fc38a6947b89539628049`, fully qualified separately in [49154245612](https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Engine/actions/runs/49154245612). No dependency package versions/checksums or graph edges changed in this pin update.

`--account-error-smoke` is a named synthetic GUI controller using a fresh owned temporary directory. Injected typed results pass through the real request completion/retry boundary: 503 plus original-cursor retry, 429 delay and early-retry rejection, empty/invalid results, expired/missing authorization, delayed same-account avatar and stale account-A response/avatar after selecting B. It checks that private fixture data never reaches public favorites/history/account-label storage or backups. It never authenticates a real Pinterest account or writes test credentials to an OS vault. Client build/controller qualification for this candidate is pending its own Actions run; shared Engine success is not a substitute.

Live approved Pinterest access remains unavailable. Actual interrupted-stream recovery and longer sampled scrolling/render-interval evidence remain separate unfinished work.
