# KCS: BIGIP6044 — HTTP retry can re-enter its response handler

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

A successful retry of the saved request can run `HTTP_REQUEST` and reach
`HTTP_RESPONSE` again. A response handler that immediately retries the
saved request each time can repeat the cycle while the backend sends a
response and the retry succeeds.

Keep a per-connection or per-request retry limit as appropriate. Record
the attempt before calling `HTTP::retry` and check the limit in the
response handler. The measured replay kept the connection variable across
attempts, so resetting that counter on every `HTTP_REQUEST` can defeat
the limit.

The configuration diagnostic covers a single attached rule that saves
`HTTP::request` in its request handler and immediately retries that saved
value in its response handler. It also highlights the reset variable when
the request handler sets the counter to zero and the response handler uses
that counter to guard the retry. A successful retry can reset the counter
again before the next response. The diagnostic is scoped to the built-in TCP
and HTTP profiles on TMOS 21.1.0.1. The appliance observation was BIG-IP VE,
TMOS 21.1.0.1 build 0.0.26, LTM HTTP/1.1.
[Appliance results](../../design/f5/bigip-appliance-confirmation.md#s4--request-lifetime-connection-reuse-and-retry) · [F5 HTTP retry](https://clouddocs.f5.com/api/irules/HTTP__retry.html)
