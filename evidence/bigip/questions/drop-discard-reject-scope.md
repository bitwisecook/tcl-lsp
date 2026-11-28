# What do `drop`, `discard`, `reject` and `event disable all` end, and what does the client see?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q16; `docs/work/name-handling/bigip-name-checks.md` section 6 item 38 (b)
- **Waiting on it:** the registry's `DropsConnection` effect for `discard`; the simulator's `discard` (keeps the connection open); `tcl-irule-test` event firing
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry says `discard` drops the connection; the simulator keeps it open. Which later handlers run decides the HUD-chain model.

## What is needed

Each command in an `HTTP_REQUEST` handler with later handlers in the same rule, another rule, `HTTP_RESPONSE` and `CLIENT_CLOSED`; client outcome and reset cause.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `drop` and `discard` behave alike: every later `HTTP_REQUEST` handler in both rules runs, the statement after `drop` in the same handler runs, nothing reaches the server, the client waits until its 5 s timeout, `CLIENT_CLOSED` fires, and the later reset cause is `No flow found for ACK`. `reject` also lets every later handler run, then resets the client (`iRule execution (reject command)`). | [hud-drop-in-http-request](../../tcl/bigip-bq-hud-drop-in-http-request.md) · [hud-discard-in-http-request](../../tcl/bigip-bq-hud-discard-in-http-request.md) · [hud-reject-in-http-request](../../tcl/bigip-bq-hud-reject-in-http-request.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Server side: `drop` or `discard` in `HTTP_RESPONSE` or `SERVER_CONNECTED` lets the statement after it and the later handler run, then `SERVER_CLOSED` and `CLIENT_CLOSED` fire; the client receives nothing and times out (reset cause `No flow found for ACK`). | [server-side-drop-in-http-response](../../tcl/bigip-bq-server-side-drop-in-http-response.md) · [server-side-drop-in-server-connected](../../tcl/bigip-bq-server-side-drop-in-server-connected.md) · [server-side-discard-in-http-response](../../tcl/bigip-bq-server-side-discard-in-http-response.md) · [server-side-discard-in-server-connected](../../tcl/bigip-bq-server-side-discard-in-server-connected.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `event disable all` after `HTTP::respond` in one rule stops the later-priority `HTTP_REQUEST` handler in another rule and its `HTTP_RESPONSE`/`CLIENT_CLOSED`; the client gets the first response. | [hud-respond-event-disable-all](../../tcl/bigip-bq-hud-respond-event-disable-all.md) |

All evidence files for this question:

- [hud-discard-in-http-request](../../tcl/bigip-bq-hud-discard-in-http-request.md)
- [hud-drop-in-http-request](../../tcl/bigip-bq-hud-drop-in-http-request.md)
- [hud-reject-in-http-request](../../tcl/bigip-bq-hud-reject-in-http-request.md)
- [hud-respond-event-disable-all](../../tcl/bigip-bq-hud-respond-event-disable-all.md)
- [server-side-discard-in-http-response](../../tcl/bigip-bq-server-side-discard-in-http-response.md)
- [server-side-discard-in-server-connected](../../tcl/bigip-bq-server-side-discard-in-server-connected.md)
- [server-side-drop-in-http-response](../../tcl/bigip-bq-server-side-drop-in-http-response.md)
- [server-side-drop-in-server-connected](../../tcl/bigip-bq-server-side-drop-in-server-connected.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q16:

```markdown
- **Q16. What `drop`, `discard`, `reject` and `event disable all` end.** Check which later events and other rules run, and what the client sees. The simulator's `discard` keeps the connection open, while the registry says `DropsConnection`. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)). Procedure for `event disable all` across rules: [bigip-name-checks](bigip-name-checks.md) item 38 (b).
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 38:

```markdown
38. **A response followed by later handlers.** (a) `bnc_ra`: `when HTTP_REQUEST priority 100 { HTTP::respond 200 content a }`; `bnc_rb`: `when HTTP_REQUEST priority 300 { log local0. "BNC38|b|[HTTP::has_responded]"; HTTP::respond 200 content b }`. (b) The same with `event disable all; return` after the `HTTP::respond` in `bnc_ra`. For each, send one request and record: whether the `b` line appears and its `has_responded` value, any Tcl error in `/var/log/ltm` (full text), the body and status the client receives, and whether the connection is reset. Confirms the prompt if in (a) `b` runs with `1` and the second respond is an error; (b) shows whether `event disable all` in one iRule stops another iRule's handler.
```


## What the answers mean

None of the three ends the current handler or the event's other handlers; they act after the event. `discard` does not reset or answer the client: it silently drops, like `drop`. `event disable all` is per connection across rules. In server-side events (`HTTP_RESPONSE`, `SERVER_CONNECTED`) `drop` and `discard` behave the same way: later handlers and `SERVER_CLOSED`/`CLIENT_CLOSED` run, nothing reaches the client and it times out.

## Still open

Nothing for 21.x.
