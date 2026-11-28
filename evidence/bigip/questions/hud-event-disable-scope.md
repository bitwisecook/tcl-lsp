# With two rules on one virtual server, in what order do their handlers run, does `event disable` act on the rule or the connection, and do they share variables?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q31; `docs/work/name-handling/bigip-name-checks.md` section 6 items 31, 34, 36, 38 (b)
- **Waiting on it:** `tcl_bigip::hud_chain`; `ai/prompts/irules_system.md.j2` ("Execution model: the HUD chain"); `irule-hud`, `irule-review`, `irule-create`, `irule-diff` skills; `tcl-irule-test` `itest_core.tcl` `fire_event`, `command_mocks.tcl` `cmd_event`; `rust/tcl-registry/src/commands/irules/event.rs` (side effects `Unknown`)
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The prompt and simulator treat all rules on a virtual server as one dispatcher with one connection frame; F5 documents it, nobody measured it.

## What is needed

Items 34, 36, 38 (b) and 31's three cases.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Equal-priority handlers in different rules run in the virtual server's rule-list order, not load order, at the default priority and at 600. | [hud-equal-priority-order-default-ab](../../tcl/bigip-bq-hud-equal-priority-order-default-ab.md) · [hud-equal-priority-order-default-ba](../../tcl/bigip-bq-hud-equal-priority-order-default-ba.md) · [hud-equal-priority-order-p600-ab](../../tcl/bigip-bq-hud-equal-priority-order-p600-ab.md) · [hud-equal-priority-order-p600-ba](../../tcl/bigip-bq-hud-equal-priority-order-p600-ba.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | A variable set in one rule's `CLIENT_ACCEPTED` is visible in another rule's `HTTP_REQUEST`; a value set there is seen by the first rule's `HTTP_RESPONSE` and by the next keep-alive request. | [hud-connection-variables-across-rules-keepalive](../../tcl/bigip-bq-hud-connection-variables-across-rules-keepalive.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `event disable` in one rule's `HTTP_REQUEST` stops the other rule's handler for that event for the rest of the connection (`second` never logged, on either request), the rest of the handler runs, both requests complete. `event HTTP_RESPONSE disable` stops `HTTP_RESPONSE` for both keep-alive requests. `event disable all` in `CLIENT_ACCEPTED` stops `HTTP_REQUEST` in both rules; traffic completes. | [event-disable-current-with-second-rule](../../tcl/bigip-bq-event-disable-current-with-second-rule.md) · [event-disable-named-response](../../tcl/bigip-bq-event-disable-named-response.md) · [event-disable-all-client-accepted](../../tcl/bigip-bq-event-disable-all-client-accepted.md) |

All evidence files for this question:

- [event-disable-all-client-accepted](../../tcl/bigip-bq-event-disable-all-client-accepted.md)
- [event-disable-current-with-second-rule](../../tcl/bigip-bq-event-disable-current-with-second-rule.md)
- [event-disable-named-response](../../tcl/bigip-bq-event-disable-named-response.md)
- [hud-connection-variables-across-rules-keepalive](../../tcl/bigip-bq-hud-connection-variables-across-rules-keepalive.md)
- [hud-equal-priority-order-default-ab](../../tcl/bigip-bq-hud-equal-priority-order-default-ab.md)
- [hud-equal-priority-order-default-ba](../../tcl/bigip-bq-hud-equal-priority-order-default-ba.md)
- [hud-equal-priority-order-p600-ab](../../tcl/bigip-bq-hud-equal-priority-order-p600-ab.md)
- [hud-equal-priority-order-p600-ba](../../tcl/bigip-bq-hud-equal-priority-order-p600-ba.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q31:

```markdown
- **Q31. `event enable` and `event disable` scope.** With two rules of different priority on one virtual server, does `event disable` act on the rule or on the connection, in what order do the handlers run, and do they share variables? It extends Q16. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)). Procedures: bigip-name-checks items 34 (order), 36 (variables) and 38 (b) (`event disable all`).
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 31:

```markdown
31. **What `event … disable` touches** (issue #1712 audit). Not a naming
    question; filed here because it needs a device. The registry stated it
    as a `ConnectionControl` write, the target the connection-terminating
    commands (`drop`, `reject`, `discard`) use, and now states its side
    effects as `Unknown` (`rust/tcl-registry/src/commands/irules/event.rs`).
    On one virtual server with one HTTP request per connection, record what
    each rule does and whether the connection survives:
    - `when HTTP_REQUEST { event disable; log local0. "after" }` and a second
      rule `when HTTP_REQUEST priority 600 { log local0. "second" }`
    - `when HTTP_REQUEST { event HTTP_RESPONSE disable }` with
      `when HTTP_RESPONSE { log local0. "response" }`
    - `when CLIENT_ACCEPTED { event disable all }` with
      `when HTTP_REQUEST { log local0. "request" }`
    If every connection completes and only the named events stop firing,
    the effect is event control and gets its own target; until answered it
    stays `Unknown`.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 34:

```markdown
34. **Order of equal-priority handlers in different iRules.** `bnc_ra`: `when HTTP_REQUEST { log local0. "BNC34|a" }`; `bnc_rb`: `when HTTP_REQUEST { log local0. "BNC34|b" }`. Send one request with `rules { bnc_ra bnc_rb }`, then `tmsh modify ltm virtual /Common/bnc_vs rules { /Common/bnc_rb /Common/bnc_ra }` and send another; then set both handlers to `priority 600` and repeat. Record the order of `a` and `b` each time. Rule-list order every time confirms F5's documentation, lets the prompt and `irule-hud` state the tie-break as measured, and lets `fire_event` take it from the rule list instead of load order; any other answer changes `hud_chain`'s ordering.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 36:

```markdown
36. **Connection variables shared between iRules and kept across keep-alive.** `bnc_ra`: `when CLIENT_ACCEPTED { set bnq36 a }` and `when HTTP_RESPONSE { log local0. "BNC36|resp|$bnq36" }`; `bnc_rb`: `when HTTP_REQUEST { log local0. "BNC36|req|[info exists bnq36]|[expr {[info exists bnq36] ? $bnq36 : {}}]"; set bnq36 b[clock clicks] }`. Send two requests on one connection (`curl http://VIP/ http://VIP/`). Confirms the prompt if the first `req` line is `1|a`, the `resp` line shows the value `bnc_rb` set, and the second `req` line shows the value from the first request.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 38:

```markdown
38. **A response followed by later handlers.** (a) `bnc_ra`: `when HTTP_REQUEST priority 100 { HTTP::respond 200 content a }`; `bnc_rb`: `when HTTP_REQUEST priority 300 { log local0. "BNC38|b|[HTTP::has_responded]"; HTTP::respond 200 content b }`. (b) The same with `event disable all; return` after the `HTTP::respond` in `bnc_ra`. For each, send one request and record: whether the `b` line appears and its `has_responded` value, any Tcl error in `/var/log/ltm` (full text), the body and status the client receives, and whether the connection is reset. Confirms the prompt if in (a) `b` runs with `1` and the second respond is an error; (b) shows whether `event disable all` in one iRule stops another iRule's handler.
```


## What the answers mean

One dispatcher, one connection frame, rule-list tie-break; `event … disable` is a per-connection event switch across rules, not a connection-terminating effect. The first runs of the three `event disable` cases hit backend failures and were repeated.

## Still open

Other releases.
