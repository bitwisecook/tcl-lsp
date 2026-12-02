# iRule event order per profile stack on 21.1 (run time)

Measured on 2 December 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26 (LTM, APM and ASM
provisioned, 4 TMMs, one NIC). Serves the event-order part of
[event-and-profile-authority](questions/event-and-profile-authority.md) and extends
[both-leg-event-order](questions/both-leg-event-order.md) beyond keep-alive HTTP. The profile graph from the same runs is
in [irule-event-profile-graph-21.1.md](irule-event-profile-graph-21.1.md).

## Method

Driver: `scripts/dev/bigip-probes/bq/event_order.py` (stacks, rule text, traffic), peers on the traffic host
`scripts/dev/bigip-probes/bq/event_order_peers.py`, fold and registry diff
`scripts/dev/bigip-probes/bq/event_order_report.py`. Raw data, every run and every log row:
`scripts/dev/bigip-probes/results/21.1-event-order.json`.

For each stack (one virtual server on 192.168.9.24:19970, SNAT automap, one pool member on the traffic host):

1. Every event the loader accepts ([event set](irule-event-set-21.1.md), less `RULE_INIT`) was checked for attachment
   to that virtual with `tmsh load sys config merge … verify` (one rule per event; nothing created).
2. One rule with a handler for **every attach-accepted event** was created and attached. Each handler runs, before any
   stack-specific Tcl:

   ```tcl
   if {![info exists bnc4_c]} { set bnc4_c [clock clicks]; set bnc4_n 0 }; incr bnc4_n
   set bnc4_lp -; foreach bnc4_k {TCP::local_port UDP::local_port} { if {![catch {$bnc4_k} bnc4_v]} { set bnc4_lp $bnc4_v; break } }
   set bnc4_cp -; foreach bnc4_k {TCP::client_port UDP::client_port} { if {![catch {$bnc4_k} bnc4_v]} { set bnc4_cp $bnc4_v; break } }
   log local0. "BNCo4|<stack>|<EVENT>|[clock clicks]|$bnc4_c|$bnc4_n|$bnc4_lp|$bnc4_cp|[TMM::cmp_unit]"
   ```

   `bnc4_c` identifies the variable frame (one per client connection, except as noted for HTTP/2 and
   `ACCESS_SESSION_CLOSED`); `bnc4_n` is the frame's sequence counter. **Side** is read from the local port the
   event's context answers with: the virtual's port 19970 is the client side, an ephemeral SNAT port the server side.
   Rows are ordered by `clock clicks` (all rows of one connection came from one TMM).
3. Traffic was sent three times per stack (`repeats`); each repeat's log rows are kept separately. A stack whose three
   repeats differ is marked below and the difference explained.

`[clock clicks -microseconds]` is refused by the 21.1 rule loader (`invalid switch: "-microseconds"`); plain
`clock clicks` returned microseconds since the epoch.

`RULE_INIT` is out of scope (it fires at load, not per connection). Handlers for `*_DATA` events fire only when a
collect is pending; the `*-collect` stacks add `TCP::collect`/`HTTP::collect`/`SSL::collect` and the matching release.

## Control: the harness reproduces the earlier measurements

| Earlier evidence | Stack here | Agreement |
|---|---|---|
| [both-sides-collect](../tcl/bigip-bq-event-order-both-sides-collect.md) (tcp+http, 2 POSTs, `HTTP::collect` both sides) | `tcp-http-post-collect` | Identical once restricted to the 11 events that run had handlers for. The extra handlers here add FLOW_INIT (first), SA_PICKED (after LB_SELECTED) and HTTP_REQUEST_RELEASE (after each HTTP_REQUEST_SEND). |
| [both-sides-collect-oneconnect](../tcl/bigip-bq-event-order-both-sides-collect-oneconnect.md) | `control-oneconnect-post-collect` | Identical: LB_SELECTED again for the second request, no SERVER_CLOSED before the run ended. |
| [q13-server-closed-oneconnect](../tcl/bigip-bq-q13-server-closed-oneconnect.md) (server-side idle timeout 5 s) | `control-oneconnect-idle5` | Identical: CLIENT_CLOSED when the client finishes, SERVER_CLOSED later, reset cause `Flow expired (sweeper) (idle timeout)` in all three repeats. |

## Result: observed sequences

`[s]` marks an event whose context is the server side; everything else ran on the client side. Each line is one client
connection of repeat 1; all three repeats were identical unless the stack says otherwise. "2 req" stacks send two
keep-alive requests on one client connection (`curl … --next …`).

### Transport only

| Stack | Sequence |
|---|---|
| `tcp` (raw proxy, 2 GETs through it) | FLOW_INIT CLIENT_ACCEPTED LB_SELECTED SA_PICKED SERVER_CONNECTED[s] CLIENT_CLOSED SERVER_CLOSED[s] |
| `tcp-collect` (`TCP::collect` both sides) | FLOW_INIT CLIENT_ACCEPTED CLIENT_DATA LB_SELECTED SA_PICKED SERVER_CONNECTED[s] SERVER_DATA[s] CLIENT_CLOSED SERVER_CLOSED[s] |
| `fastl4` (no collect) | FLOW_INIT CLIENT_ACCEPTED LB_SELECTED SA_PICKED CLIENT_DATA SERVER_DATA[s] CLIENT_DATA SERVER_CONNECTED[s] then CLIENT_DATA / SERVER_DATA[s] for every packet … SERVER_CLOSED[s] CLIENT_CLOSED |
| `udp` (one datagram, echo) | FLOW_INIT CLIENT_ACCEPTED LB_SELECTED SA_PICKED CLIENT_DATA SERVER_CONNECTED[s] SERVER_DATA[s] (no CLOSED events within 3 s: UDP idle timeout) |

On fastL4 `CLIENT_DATA` and `SERVER_DATA` fire for every packet without any collect, and the first `SERVER_DATA` came
**before** `SERVER_CONNECTED`. On UDP `CLIENT_DATA` fires without a collect, after load balancing.

### HTTP family (2 req)

| Stack | Sequence |
|---|---|
| `tcp-http` | FLOW_INIT CLIENT_ACCEPTED · HTTP_REQUEST LB_SELECTED SA_PICKED SERVER_CONNECTED[s] HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] HTTP_RESPONSE[s] HTTP_RESPONSE_RELEASE · HTTP_REQUEST HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] HTTP_RESPONSE[s] HTTP_RESPONSE_RELEASE · CLIENT_CLOSED SERVER_CLOSED[s] |
| `tcp-http-post-collect` | as `tcp-http` with HTTP_REQUEST_DATA after each HTTP_REQUEST and HTTP_RESPONSE_DATA[s] after each HTTP_RESPONSE |
| `tcp-http-oneconnect` | as `tcp-http` but LB_SELECTED SA_PICKED again after the second HTTP_REQUEST, and no SERVER_CLOSED (pooled). Repeats 2–3 had no SERVER_CONNECTED at all: the server connection pooled by repeat 1 was reused. |
| `tcp-clientssl-http` | FLOW_INIT CLIENT_ACCEPTED CLIENTSSL_CLIENTHELLO CLIENTSSL_HANDSHAKE · (HTTP as `tcp-http`) · **SERVER_CLOSED[s] CLIENT_CLOSED** |
| `tcp-clientssl-http-serverssl` | … SERVER_CONNECTED[s] SERVERSSL_CLIENTHELLO_SEND[s] SERVERSSL_SERVERHELLO[s] SERVERSSL_SERVERCERT[s] SERVERSSL_HANDSHAKE[s] HTTP_REQUEST_SEND[s] … SERVER_CLOSED[s] CLIENT_CLOSED |
| `tcp-clientssl-serverssl-collect` | … CLIENTSSL_HANDSHAKE CLIENTSSL_DATA HTTP_REQUEST … SERVERSSL_HANDSHAKE[s] HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] SERVERSSL_DATA[s] HTTP_RESPONSE[s] … (second request: no *SSL_DATA, the collect was released) |
| `http2` (TLS+ALPN h2, 2 streams, HTTP/1.1 to server) | FLOW_INIT CLIENT_ACCEPTED CLIENTSSL_CLIENTHELLO CLIENTSSL_HANDSHAKE · HTTP_REQUEST LB_SELECTED SA_PICKED SERVER_CONNECTED[s] HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] HTTP_RESPONSE[s] HTTP_RESPONSE_RELEASE · HTTP_REQUEST HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] HTTP_RESPONSE[s] HTTP_RESPONSE_RELEASE · CLIENT_CLOSED SERVER_CLOSED[s] |
| `websocket` | FLOW_INIT CLIENT_ACCEPTED HTTP_REQUEST LB_SELECTED SA_PICKED **WS_REQUEST** SERVER_CONNECTED[s] HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] HTTP_RESPONSE[s] **WS_RESPONSE[s]** HTTP_RESPONSE_RELEASE **HTTP_DISABLED** WS_CLIENT_FRAME WS_CLIENT_FRAME_DONE WS_SERVER_FRAME[s] WS_SERVER_FRAME_DONE[s] (once per frame: text, then close) SERVER_CLOSED[s]/CLIENT_CLOSED (order raced between repeats) |
| `stream` (stream profile, 2 matches per response) | … HTTP_RESPONSE[s] HTTP_RESPONSE_RELEASE STREAM_MATCHED[s] STREAM_MATCHED[s] … |
| `html` (tag- and comment-raise rules) | … LB_SELECTED SA_PICKED **REWRITE_REQUEST** SERVER_CONNECTED[s] … HTTP_RESPONSE[s] **REWRITE_RESPONSE** HTTP_RESPONSE_RELEASE HTML_COMMENT_MATCHED HTML_TAG_MATCHED … (comment and tag fire in document order) |
| `rewrite` (uri-translation) | … LB_SELECTED SA_PICKED REWRITE_REQUEST SERVER_CONNECTED[s] … HTTP_RESPONSE[s] REWRITE_RESPONSE HTTP_RESPONSE_RELEASE …; REWRITE_REQUEST_DONE and REWRITE_RESPONSE_DONE did not fire |
| `request-log` | identical to `tcp-http`: the profile adds no events |
| `botdefense` | HTTP_REQUEST BOTDEFENSE_REQUEST BOTDEFENSE_ACTION LB_SELECTED … per request |
| `asm` (own Rapid-Deployment policy via an LTM policy, transparent) | identical to `tcp-http`: no ASM_* event fired (the policy does not raise iRule events) |
| `apm-http` (APM over plain HTTP) | HTTP_REQUEST ACCESS_SESSION_STARTED HTTP_RESPONSE_RELEASE CLIENT_CLOSED, every time: the client does not return APM's secure session cookie over HTTP, so the policy never completes. Kept to show that ACCESS_SESSION_STARTED fires without completion. |

### Other protocols

| Stack | Sequence |
|---|---|
| `sip-tcp` (OPTIONS → 200) | FLOW_INIT CLIENT_ACCEPTED SIP_REQUEST LB_SELECTED SA_PICKED SERVER_CONNECTED[s] SIP_REQUEST_SEND[s] SIP_RESPONSE[s] SIP_RESPONSE_SEND SERVER_CLOSED[s] CLIENT_CLOSED |
| `sip-udp` | FLOW_INIT CLIENT_ACCEPTED CLIENT_DATA SIP_REQUEST LB_SELECTED SA_PICKED SERVER_CONNECTED[s] SIP_REQUEST_SEND[s] SERVER_DATA[s] SIP_RESPONSE[s] SIP_RESPONSE_SEND |
| `mqtt` (CONNECT, PUBLISH QoS1, PINGREQ, DISCONNECT) | FLOW_INIT CLIENT_ACCEPTED MQTT_CLIENT_INGRESS LB_SELECTED SA_PICKED SERVER_CONNECTED[s] then MQTT_SERVER_INGRESS[s] / MQTT_CLIENT_INGRESS alternating per message … CLIENT_CLOSED SERVER_CLOSED[s]; no MQTT_*_EGRESS, *_DATA or MQTT_CLIENT_SHUTDOWN |
| `diameter` (CER → CEA) | FLOW_INIT CLIENT_ACCEPTED DIAMETER_INGRESS LB_SELECTED SA_PICKED SERVER_CONNECTED[s] DIAMETER_EGRESS[s] DIAMETER_INGRESS[s] DIAMETER_EGRESS CLIENT_CLOSED SERVER_CLOSED[s] |
| `dns` (udp + dns profile, one A query) | FLOW_INIT CLIENT_ACCEPTED CLIENT_DATA DNS_REQUEST LB_SELECTED SA_PICKED SERVER_CONNECTED[s] SERVER_DATA[s] DNS_RESPONSE |

### Composite HTTPS reverse proxy (coordinator addendum)

(a) = `tcp clientssl serverssl http oneconnect httpcompression`, 2 req over HTTPS.

| Stack | Sequence (per client connection) |
|---|---|
| (a) `comp-a` | FLOW_INIT CLIENT_ACCEPTED CLIENTSSL_CLIENTHELLO CLIENTSSL_HANDSHAKE · HTTP_REQUEST LB_SELECTED SA_PICKED SERVER_CONNECTED[s] SERVERSSL_CLIENTHELLO_SEND[s] SERVERSSL_SERVERHELLO[s] SERVERSSL_SERVERCERT[s] SERVERSSL_HANDSHAKE[s] HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] HTTP_RESPONSE[s] HTTP_RESPONSE_RELEASE · HTTP_REQUEST LB_SELECTED SA_PICKED HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] HTTP_RESPONSE[s] HTTP_RESPONSE_RELEASE · CLIENT_CLOSED (server connection pooled) |
| (a) + collect | as (a) with HTTP_REQUEST_DATA after each HTTP_REQUEST and HTTP_RESPONSE_DATA[s] after each HTTP_RESPONSE |
| (b) (a) + APM (allow-only, no auth) | conn 1: … HTTP_REQUEST **ACCESS_SESSION_STARTED** HTTP_RESPONSE_RELEASE CLIENT_CLOSED (302 to /my.policy) · conn 2 (/my.policy): … CLIENTSSL_HANDSHAKE **ACCESS_POLICY_AGENT_EVENT ACCESS_POLICY_COMPLETED** — no HTTP_REQUEST, no CLIENT_CLOSED logged in that frame · conn 3, 4 (each GET after the redirect): … HTTP_REQUEST **ACCESS_ACL_ALLOWED** LB_SELECTED SA_PICKED SERVER_CONNECTED[s] SERVERSSL_*[s] … HTTP_RESPONSE_RELEASE CLIENT_CLOSED · conn 5 (/vdesk/hangup.php3): … CLIENTSSL_HANDSHAKE SERVER_CLOSED[s] CLIENT_CLOSED · then **ACCESS_SESSION_CLOSED** in a frame of its own (same frame id across repeats) |
| (c) (a) + ASM (`ASM::enable` of the owner's compiled blocking policy, read-only) | clean: HTTP_REQUEST **ASM_REQUEST_DONE** LB_SELECTED SA_PICKED … per request · XSS/SQLi request: HTTP_REQUEST ASM_REQUEST_DONE **ASM_REQUEST_BLOCKING** HTTP_RESPONSE_RELEASE CLIENT_CLOSED (no LB, no server side). ASM_REQUEST_VIOLATION did not fire. |
| (d) (a) + bot-defense | HTTP_REQUEST **BOTDEFENSE_REQUEST BOTDEFENSE_ACTION** LB_SELECTED … per request |
| (c)+(d) | HTTP_REQUEST BOTDEFENSE_REQUEST BOTDEFENSE_ACTION ASM_REQUEST_DONE LB_SELECTED …; blocked: … ASM_REQUEST_DONE ASM_REQUEST_BLOCKING HTTP_RESPONSE_RELEASE |
| (b)+(c)+(d) | after the policy: HTTP_REQUEST **ACCESS_ACL_ALLOWED BOTDEFENSE_REQUEST BOTDEFENSE_ACTION ASM_REQUEST_DONE** LB_SELECTED SA_PICKED … |

Non-identical repeats in the composites are all OneConnect reuse: a later repeat's first request reused the server
connection pooled by the previous repeat, so SERVER_CONNECTED and the SERVERSSL_* events are missing from it.

### Outcome variants

| Variant | tcp+http | (a) HTTPS composite |
|---|---|---|
| `HTTP::respond 200` in HTTP_REQUEST | FLOW_INIT CLIENT_ACCEPTED HTTP_REQUEST HTTP_REQUEST CLIENT_CLOSED — no LB, no server side, **no HTTP_RESPONSE_RELEASE** | same after the CLIENTSSL events |
| `reject` in HTTP_REQUEST | FLOW_INIT CLIENT_ACCEPTED HTTP_REQUEST CLIENT_CLOSED (RST `iRule execution (reject command)`); second curl transfer is a new connection, same sequence | same after CLIENTSSL events |
| `drop` in HTTP_REQUEST | FLOW_INIT CLIENT_ACCEPTED HTTP_REQUEST CLIENT_CLOSED at once; the client times out after 8 s and its next packet makes a lone FLOW_INIT (then RST `No flow found for ACK`) | not run |
| pool with no members | … HTTP_REQUEST LB_FAILED CLIENT_CLOSED (no LB_SELECTED; RST `No pool member available`) | same |
| member port refused | … HTTP_REQUEST LB_SELECTED SA_PICKED LB_FAILED SERVER_CLOSED[s] CLIENT_CLOSED (no SERVER_CONNECTED) | same |
| client RST mid-header | FLOW_INIT CLIENT_ACCEPTED CLIENT_CLOSED (no HTTP_REQUEST) | … CLIENTSSL_HANDSHAKE CLIENT_CLOSED |
| server answers `Connection: close` | CLIENT_CLOSED SERVER_CLOSED[s] after the first response; the second request comes on a new client connection | with OneConnect the client connection survives: … HTTP_RESPONSE_RELEASE **SERVER_CLOSED[s]** HTTP_REQUEST LB_SELECTED SA_PICKED **SERVER_CONNECTED[s] SERVERSSL_*[s]** … CLIENT_CLOSED |
| server closes without answering | … HTTP_REQUEST_SEND[s] HTTP_REQUEST_RELEASE[s] SERVER_CLOSED[s] CLIENT_CLOSED (curl: empty reply) | same after SERVERSSL_* |

### Several rules and an LTM policy

`multi-rules`: four rules attached in the order r1 r2 r3 r4, each with CLIENT_ACCEPTED, HTTP_REQUEST, LB_SELECTED,
HTTP_RESPONSE, CLIENT_CLOSED; r3 carries a rule-level `priority 100`; r4 has `when CLIENT_ACCEPTED priority 1` and
`when HTTP_REQUEST priority 900`. Observed, every event and every repeat:

```text
CLIENT_ACCEPTED: r4 (1) r3 (100) r1 (500) r2 (500)
HTTP_REQUEST:    r3 (100) r1 (500) r2 (500) r4 (900)
other events:    r3 r1 r2 r4   (r4 default 500, after r1 r2 by attach order)
```

Lower priority runs first; equal priority runs in the virtual's rule-list order; a handler's own `priority` overrides the
rule-level one for that handler only.

`multi-rules-policy`: an LTM policy with a request `log` action, a `forward select pool` action and a response `log`
action beside one rule. Per request, all three repeats: the policy's request actions run **before HTTP_REQUEST**
(CLIENT_ACCEPTED → policy request log → HTTP_REQUEST → LB_SELECTED) and its response actions **before HTTP_RESPONSE**
(HTTP_REQUEST_SEND → policy response log → HTTP_RESPONSE). The policy log lines carry no connection frame (`tcl:`
expressions in a policy run outside the rule's variables).

### Per-connection, per-request, side

From the 2-request stacks:

- Once per client connection: FLOW_INIT, CLIENT_ACCEPTED, CLIENTSSL_CLIENTHELLO, CLIENTSSL_HANDSHAKE, CLIENT_CLOSED.
- Once per request: HTTP_REQUEST, HTTP_REQUEST_DATA, HTTP_REQUEST_SEND, HTTP_REQUEST_RELEASE, HTTP_RESPONSE,
  HTTP_RESPONSE_DATA, HTTP_RESPONSE_RELEASE, BOTDEFENSE_REQUEST, BOTDEFENSE_ACTION, ASM_REQUEST_DONE,
  ACCESS_ACL_ALLOWED, REWRITE_REQUEST, REWRITE_RESPONSE; HTML_*_MATCHED and STREAM_MATCHED once per match.
- **Once per load-balancing decision**: LB_SELECTED and SA_PICKED — once per client connection without OneConnect,
  once per request with it.
- **Once per server-side connection**: SERVER_CONNECTED, SERVERSSL_CLIENTHELLO_SEND, SERVERSSL_SERVERHELLO,
  SERVERSSL_SERVERCERT, SERVERSSL_HANDSHAKE, SERVER_CLOSED — they repeat inside one client connection when the server
  closes and OneConnect opens a new one, and are absent when OneConnect reuses a pooled connection.
- Client side: FLOW_INIT, CLIENT_*, CLIENTSSL_*, HTTP_REQUEST, HTTP_REQUEST_DATA, **LB_SELECTED, SA_PICKED, LB_FAILED**,
  **HTTP_RESPONSE_RELEASE**, HTTP_DISABLED, WS_REQUEST, WS_CLIENT_*, REWRITE_REQUEST, **REWRITE_RESPONSE**, HTML_*,
  BOTDEFENSE_*, ASM_*, ACCESS_* (except SESSION_CLOSED), SIP_REQUEST, **SIP_RESPONSE_SEND**, **DNS_RESPONSE**,
  MQTT_CLIENT_INGRESS, DIAMETER_INGRESS from the client, DIAMETER_EGRESS to the client.
- Server side: SERVER_*, SERVERSSL_*, HTTP_REQUEST_SEND, HTTP_REQUEST_RELEASE, HTTP_RESPONSE, HTTP_RESPONSE_DATA,
  WS_RESPONSE, WS_SERVER_*, **STREAM_MATCHED**, SIP_REQUEST_SEND, SIP_RESPONSE, MQTT_SERVER_INGRESS,
  DIAMETER_EGRESS to the server, DIAMETER_INGRESS from the server.
- HTTP/2: CLIENT_CLOSED ran in the connection's variable frame (its counter continued from CLIENTSSL_HANDSHAKE), while
  HTTP_REQUEST onward ran in a frame that started as a copy of the connection frame at the first HTTP_REQUEST (its
  counter continued from the same value: HTTP_REQUEST and CLIENT_CLOSED both had sequence 5); the second stream and
  SERVER_CLOSED continued that frame's counter. Variables set in an HTTP/2 request handler are therefore not visible in
  CLIENT_CLOSED.
- ACCESS_SESSION_CLOSED ran in a frame that persisted across sessions (same frame id in all three repeats) and fired in
  rules on **other** virtual servers: rules on later stacks without an access profile logged it when the sessions
  of an earlier APM stack expired.

## Registry comparison

Compared with `rust/tcl-registry/src/events/event_order.rs` (`master_order`, `once_per_connection`, `per_request`),
`flow_chains.rs` and the event property table (side), at the `work` checkout of 2 December 2026. The machine diff per
stack is `registry_diffs` in the results file. Disagreements and proposed fixes:

| # | Registry | Observed | Proposed change |
|---|---|---|---|
| 1 | FLOW_INIT gated on a `FLOW` profile; absent from every flow chain | First event of every stack (tcp, udp, fastL4, all L7 stacks), client side | Ungate FLOW_INIT; prepend it to every chain |
| 2 | SERVER_INIT unconditional in every chain, after SA_PICKED | Never fired on any stack | Make it conditional (or drop it from the chains) |
| 3 | CLIENTSSL_SERVERHELLO_SEND unconditional in the TLS chains | Never fired on any TLS stack (also CLIENTSSL_CLIENTCERT: no client certificate requested) | Make both conditional |
| 4 | SERVER_CLOSED before CLIENT_CLOSED (master order and chains) | tcp, tcp+http, stream, html, rewrite, mqtt, diameter, http2: CLIENT_CLOSED first. clientssl stacks without OneConnect, sip-tcp, server abort, LB failure: SERVER_CLOSED first. With OneConnect: no SERVER_CLOSED within the client connection | Treat the two as unordered (who closes first decides), and SERVER_CLOSED as optional under OneConnect |
| 5 | LB_FAILED before SA_PICKED | Refused member: LB_SELECTED SA_PICKED LB_FAILED; empty pool: LB_FAILED alone | Put LB_FAILED after SA_PICKED |
| 6 | CLIENT_DATA before LB_SELECTED | True for `TCP::collect` on tcp; on UDP and fastL4 CLIENT_DATA fires (without a collect) after LB_SELECTED SA_PICKED | Transport-dependent position; UDP/fastL4 fire CLIENT_DATA/SERVER_DATA without a collect, per datagram/packet |
| 7 | SERVER_CONNECTED before SERVER_DATA | fastL4: first SERVER_DATA before SERVER_CONNECTED | fastL4 exception |
| 8 | SERVERSSL_DATA before HTTP_REQUEST_SEND | `SSL::collect` in SERVERSSL_HANDSHAKE: SERVERSSL_DATA after HTTP_REQUEST_SEND/RELEASE, before HTTP_RESPONSE (it carries the response record) | Move SERVERSSL_DATA after HTTP_REQUEST_RELEASE |
| 9 | ACCESS_ACL_ALLOWED after LB/SERVER_INIT; ACCESS_POLICY_* right after ACCESS_SESSION_STARTED | ACCESS_ACL_ALLOWED directly after HTTP_REQUEST, before BOTDEFENSE/ASM/LB; ACCESS_SESSION_STARTED after HTTP_REQUEST on the first request, followed by HTTP_RESPONSE_RELEASE (redirect); ACCESS_POLICY_AGENT_EVENT/COMPLETED on the `/my.policy` connection with **no** HTTP_REQUEST | Reorder; model the APM policy round trip as a separate connection |
| 10 | ASM_REQUEST_DONE after IN_DOSL7_ATTACK, BOTDEFENSE_* after HTTP_RESPONSE | HTTP_REQUEST → ACCESS_ACL_ALLOWED → BOTDEFENSE_REQUEST → BOTDEFENSE_ACTION → ASM_REQUEST_DONE → (ASM_REQUEST_BLOCKING → HTTP_RESPONSE_RELEASE) or LB_SELECTED | Move BOTDEFENSE_* before ASM_REQUEST_DONE and both before LB_SELECTED |
| 11 | HTML_*_MATCHED, STREAM_MATCHED before HTTP_RESPONSE_RELEASE; HTML_TAG before HTML_COMMENT | After HTTP_RESPONSE_RELEASE; HTML events in document order | Move after HTTP_RESPONSE_RELEASE; no fixed HTML_TAG/HTML_COMMENT order |
| 12 | Only REWRITE_*_DONE in the master order | REWRITE_REQUEST after SA_PICKED (before SERVER_CONNECTED), REWRITE_RESPONSE after HTTP_RESPONSE (before HTTP_RESPONSE_RELEASE); both also fire with an `html` profile and no rewrite profile; *_DONE never fired | Add REWRITE_REQUEST/REWRITE_RESPONSE at those positions; mark *_DONE conditional |
| 13 | No WS_* / HTTP_DISABLED positions | WS_REQUEST after SA_PICKED (before SERVER_CONNECTED), WS_RESPONSE after HTTP_RESPONSE, HTTP_DISABLED after the upgrade's HTTP_RESPONSE_RELEASE, then WS frames | Add |
| 14 | SIP: SERVER_DATA before SIP_REQUEST_SEND | UDP SIP: SIP_REQUEST_SEND then SERVER_DATA (the reply) then SIP_RESPONSE | Reorder |
| 15 | `udp_dns` chain = DNS_REQUEST LB_SELECTED DNS_RESPONSE | FLOW_INIT CLIENT_ACCEPTED CLIENT_DATA DNS_REQUEST LB_SELECTED SA_PICKED SERVER_CONNECTED[s] SERVER_DATA[s] DNS_RESPONSE (client side) | Replace the chain |
| 16 | `per_request` contains LB_SELECTED, SA_PICKED, SERVER_CONNECTED, SERVER_CLOSED, SERVERSSL_* | See the classification above | Add two classes: per LB decision (per request only under OneConnect) and per server connection |
| 17 | `once_per_connection` contains ACCESS_SESSION_CLOSED, ACCESS_POLICY_* | ACCESS_SESSION_CLOSED is per session, not tied to a client connection, and reaches rules on other virtuals; ACCESS_POLICY_* fire on the policy connection | Classify as per session |
| 18 | Side (event props): STREAM_MATCHED client only; ACCESS_SESSION_CLOSED client; DIAMETER_INGRESS client only; LB_SELECTED, SERVER_*, HTTP_RESPONSE*, HTTP_REQUEST_SEND/RELEASE both sides | STREAM_MATCHED server; ACCESS_SESSION_CLOSED no client connection; DIAMETER_INGRESS/EGRESS both sides by direction; LB_SELECTED/SA_PICKED/LB_FAILED client; SERVER_*, HTTP_REQUEST_SEND/RELEASE, HTTP_RESPONSE, HTTP_RESPONSE_DATA server; HTTP_RESPONSE_RELEASE client | Narrow the side flags to the observed side |
| 19 | HTTP::respond flow (TS-03) | No HTTP_RESPONSE_RELEASE after `HTTP::respond` in HTTP_REQUEST; the next keep-alive request still fires HTTP_REQUEST | Model `HTTP::respond` as ending the request's events at HTTP_REQUEST |
| 20 | Rule priority / several rules; LTM policies not modelled | Handlers run by ascending priority (handler-level `priority` over rule-level, default 500), ties in rule-list order; LTM policy request actions before HTTP_REQUEST, response actions before HTTP_RESPONSE | Model multi-rule ordering by (priority, list position); place policy actions before the matching HTTP event |

## Limits

- One release (21.1.0.1 build 0.0.26), VE, single NIC; fastL4 ran in software (no ePVA).
- Events with no traffic trigger here are listed in the [graph evidence](irule-event-profile-graph-21.1.md) with the
  reason. ASM ran with an owner-provided blocking policy referenced read-only through `ASM::enable`; a policy that
  raises violation events (ASM_REQUEST_VIOLATION) was not available. The APM policy had no authentication, ACL or
  per-request policy, so ACCESS_ACL_DENIED and ACCESS_PER_REQUEST_AGENT_EVENT were not exercised.
- Handlers for every attachable event were present at once; the presence of a handler did not change behaviour in any
  stack (the outcomes match the earlier single-purpose evidence), but this was not tested event by event.
- HTTP/2 used one curl process with `--next`, i.e. sequential streams on one connection, not concurrent streams.
- No TMM restart or crash occurred during the runs.
