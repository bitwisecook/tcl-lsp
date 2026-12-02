# In what order do client- and server-side events fire for keep-alive requests with `HTTP::collect` on both sides, with and without OneConnect?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q13
- **Waiting on it:** `docs/design/registry/model/360-spectcl-f5-integration.md` (event order and conditional events); `f5-cli explain_flow`; the registry's event-order model
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The event-order model and `explain_flow` order events from tables nobody measured for the server side and keep-alive.

## What is needed

Two keep-alive POSTs on one client connection, every handler logging a per-connection sequence number, with and without `oneconnect`.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Without OneConnect: CLIENT_ACCEPTED, HTTP_REQUEST, HTTP_REQUEST_DATA, LB_SELECTED, SERVER_CONNECTED, HTTP_REQUEST_SEND, HTTP_RESPONSE, HTTP_RESPONSE_DATA, HTTP_RESPONSE_RELEASE, then for the second request HTTP_REQUEST, HTTP_REQUEST_DATA, HTTP_REQUEST_SEND, HTTP_RESPONSE, HTTP_RESPONSE_DATA, HTTP_RESPONSE_RELEASE, then CLIENT_CLOSED and SERVER_CLOSED. With OneConnect, LB_SELECTED fires again for the second request and SERVER_CLOSED did not appear before the run ended. | [event-order-both-sides-collect](../../tcl/bigip-bq-event-order-both-sides-collect.md) · [event-order-both-sides-collect-oneconnect](../../tcl/bigip-bq-event-order-both-sides-collect-oneconnect.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | With OneConnect and a 5 s server-side idle timeout, CLIENT_CLOSED fires when the client finishes and SERVER_CLOSED 9 s later, when the pooled server connection idles out (reset cause `Flow expired (sweeper) (idle timeout)`). | [q13-server-closed-oneconnect](../../tcl/bigip-bq-q13-server-closed-oneconnect.md) |
| 2026-12-02 | 21.1.0.1 build 0.0.26 | TMM traffic | Rerun with the all-events harness (handlers for every attachable event): identical sequences for both cases and the idle-timeout case, with FLOW_INIT first, SA_PICKED after each LB_SELECTED and HTTP_REQUEST_RELEASE after each HTTP_REQUEST_SEND added. Extended to 48 profile stacks (TLS, HTTP/2, WebSocket, APM, ASM, bot defense, SIP, MQTT, Diameter, DNS, outcome variants). | [irule-event-order-21.1](../irule-event-order-21.1.md) |

All evidence files for this question:

- [event-order-both-sides-collect](../../tcl/bigip-bq-event-order-both-sides-collect.md)
- [event-order-both-sides-collect-oneconnect](../../tcl/bigip-bq-event-order-both-sides-collect-oneconnect.md)
- [q13-server-closed-oneconnect](../../tcl/bigip-bq-q13-server-closed-oneconnect.md)
- [irule-event-order-21.1](../irule-event-order-21.1.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q13:

```markdown
- **Q13. Both-leg event order and conditional events.** Run a full trace with `HTTP::collect` on both sides, with and without OneConnect, on 17.1, 17.5 and 21.1. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)).
```


## What the answers mean

Without OneConnect, load balancing happens once per client connection; with it, once per request. `clientside` from SERVER_CLOSED errors once the client side is gone (first run, kept in the evidence).

## Still open

Nothing for 21.x.
