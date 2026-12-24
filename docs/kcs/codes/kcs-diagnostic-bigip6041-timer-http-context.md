# BIGIP6041 — HTTP read in a timer callback

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

A one-shot iRules timer scheduled from `HTTP_REQUEST` can run with its
original client-side context and connection variables. The zero-argument
`HTTP::uri` getter and the explicit `HTTP::header value NAME` getter both need
cached HTTP headers. On the measured appliance both failed inside the callback,
including while a subsequent request was in flight.

Capture the URI or header value in `HTTP_REQUEST` before scheduling the
callback. If multiple requests on one connection can schedule overlapping
callbacks, give each callback its own captured value.

The configuration diagnostic is limited to the measured TMOS 21.1.0.1
HTTP/1.1 TCP and HTTP deployment and literal one-shot callback bodies.
The appliance was BIG-IP VE, TMOS 21.1.0.1 build 0.0.26.
[Appliance results](../../design/f5/bigip-appliance-confirmation.md#s5--scheduled-callback-scope)
[STATE-5 follow-up results](https://github.com/bitwisecook/tcl-lsp/blob/3083007c59d68874f7b43e0e50b68c11749fbc65/docs/design/f5/bigip-21-follow-up-results.md#state-5--timer-scope-across-request-boundaries-and-closure-slot-3)
