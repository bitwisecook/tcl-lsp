# Do `pool`, `persist` and an inserted header persist across keep-alive requests, with and without OneConnect?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q17; `docs/work/name-handling/bigip-name-checks.md` section 6 item 36
- **Waiting on it:** `tcl_bigip::hud_chain`; `tcl-irule-test` request lifecycle
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The simulator resets per-request state; the device may not.

## What is needed

Two keep-alive requests; the first sets `pool` / inserts a header; observe the second at the server and in `HTTP_REQUEST_SEND`.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | An inserted header reaches only the request it was inserted on, with or without OneConnect, and is visible to `HTTP::header` in `HTTP_REQUEST_SEND` through `clientside`. | [lifetime-header-insert-keepalive](../../tcl/bigip-bq-lifetime-header-insert-keepalive.md) · [lifetime-header-insert-keepalive-oneconnect](../../tcl/bigip-bq-lifetime-header-insert-keepalive-oneconnect.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | A `pool` chosen on the first request stays chosen for the second without OneConnect; with OneConnect the second request goes back to the virtual server's default pool. | [lifetime-pool-keepalive](../../tcl/bigip-bq-lifetime-pool-keepalive.md) · [lifetime-pool-keepalive-oneconnect](../../tcl/bigip-bq-lifetime-pool-keepalive-oneconnect.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Plain variables persist across the requests of one connection and are shared between rules (see connection variables). | [hud-connection-variables-across-rules-keepalive](../../tcl/bigip-bq-hud-connection-variables-across-rules-keepalive.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `persist uie` on the first request creates a record that `persist lookup` returns on the second request, with and without OneConnect (under OneConnect LB_SELECTED runs again for the second request). A single pool member cannot show whether the second request was steered by it. | [q17-persist-uie-keepalive](../../tcl/bigip-bq-q17-persist-uie-keepalive.md) · [q17-persist-uie-keepalive-oneconnect](../../tcl/bigip-bq-q17-persist-uie-keepalive-oneconnect.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Two members: the request that picked :19914 explicitly made no record (`persist lookup` empty); the next request's record pointed at :19913 and every later request on every TMM found it and went to :19913. (The unpinned two-member run could not show steering because round robin restarts at the first member on each TMM.) | [lifetime-persist-steering-pinned](../../tcl/bigip-bq-lifetime-persist-steering-pinned.md) · [lifetime-persist-steering-two-members](../../tcl/bigip-bq-lifetime-persist-steering-two-members.md) |

All evidence files for this question:

- [hud-connection-variables-across-rules-keepalive](../../tcl/bigip-bq-hud-connection-variables-across-rules-keepalive.md)
- [lifetime-header-insert-keepalive](../../tcl/bigip-bq-lifetime-header-insert-keepalive.md)
- [lifetime-header-insert-keepalive-oneconnect](../../tcl/bigip-bq-lifetime-header-insert-keepalive-oneconnect.md)
- [lifetime-persist-steering-pinned](../../tcl/bigip-bq-lifetime-persist-steering-pinned.md)
- [lifetime-persist-steering-two-members](../../tcl/bigip-bq-lifetime-persist-steering-two-members.md)
- [lifetime-pool-keepalive](../../tcl/bigip-bq-lifetime-pool-keepalive.md)
- [lifetime-pool-keepalive-oneconnect](../../tcl/bigip-bq-lifetime-pool-keepalive-oneconnect.md)
- [q17-persist-uie-keepalive](../../tcl/bigip-bq-q17-persist-uie-keepalive.md)
- [q17-persist-uie-keepalive-oneconnect](../../tcl/bigip-bq-q17-persist-uie-keepalive-oneconnect.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q17:

```markdown
- **Q17. Field lifetimes.** Check whether `pool`, `persist` and an inserted header persist across keep-alive requests, with and without OneConnect, and whether `HTTP::header insert` is visible in `HTTP_REQUEST_SEND`. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)). Connection variables across keep-alive: bigip-name-checks item 36.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 36:

```markdown
36. **Connection variables shared between iRules and kept across keep-alive.** `bnc_ra`: `when CLIENT_ACCEPTED { set bnq36 a }` and `when HTTP_RESPONSE { log local0. "BNC36|resp|$bnq36" }`; `bnc_rb`: `when HTTP_REQUEST { log local0. "BNC36|req|[info exists bnq36]|[expr {[info exists bnq36] ? $bnq36 : {}}]"; set bnq36 b[clock clicks] }`. Send two requests on one connection (`curl http://VIP/ http://VIP/`). Confirms the prompt if the first `req` line is `1|a`, the `resp` line shows the value `bnc_rb` set, and the second `req` line shows the value from the first request.
```


## What the answers mean

Headers are per request. The `pool` selection is per server-side connection: it lasts as long as the server connection does, and OneConnect detaches it per request. Persistence records outlive the request that made them, are shared by all TMMs, and steer: with two members, every request on every TMM followed the first record. A request that picks its member explicitly (`pool … member …`) creates no record.

## Still open

Nothing for 21.x.
