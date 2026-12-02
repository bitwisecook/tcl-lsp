# iRule event ↔ profile graph on 21.1 (attach time and run time)

Measured on 2 December 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26 (LTM, APM and ASM
provisioned). Same runs as [the event-order evidence](irule-event-order-21.1.md); serves
[event-and-profile-authority](questions/event-and-profile-authority.md).

## Method

Two separate facts per (event, profile stack):

- **Attach**: does `tmsh load sys config merge … verify` accept a one-handler rule for the event together with a
  virtual server carrying the stack's profiles? 162 events (the [loader's 163](irule-event-set-21.1.md) less
  `RULE_INIT`) × 48 stacks (7,776 verdicts), driver `scripts/dev/bigip-probes/bq/event_order.py` (`attach_check`), nothing created.
  A refusal is always `01071912:3: EVENT event in rule (…) requires an associated P1 or P2 … profile on the
  virtual-server (…)`.
- **Fires**: did the event's handler log at run time on that stack under the stack's traffic (three repeats)?

Raw data (per stack: `attach.accepted`, `attach.refused` with the message, `fired`, `accepted_not_fired`):
`scripts/dev/bigip-probes/results/21.1-event-order.json`.

The static model compared against is the checker-derived `events.tsv` / `hierarchy.tsv` of
`irule-model-21.1.0.1-0.0.26` (kept outside the repository; column 3 of `events.tsv` is the checker's attach profile
list) and the registry's `implied_profiles` / `transport` per event (`dump_specs meta-events-props`, 2 December 2026).

## Result: attach

Attach acceptance depends only on which profile **types** are on the virtual; it matched the checker's attach column
(`events.tsv` column 3) for all 7,776 (event, stack) verdicts — no exception.

- 59 events attach to **any** virtual, including `udp`-only and `fastL4`-only ones: ACCESS2_POLICY_EXPRESSION_EVAL,
  ACCESS_PER_REQUEST_AGENT_EVENT, ACCESS_SAML_ASSERTION, ACCESS_SAML_AUTHN, ACCESS_SAML_SLO_REQ, ACCESS_SAML_SLO_RESP,
  ACCESS_SESSION_CLOSED, CLIENT_ACCEPTED, CLIENT_CLOSED, CLIENT_DATA, CONNECTOR_OPEN, FLOW_INIT, HTTP_REJECT,
  IVS_ENTRY_REQUEST, IVS_ENTRY_RESPONSE, L7CHECK_CLIENT_DATA, L7CHECK_SERVER_DATA, LB_FAILED, LB_QUEUED, LB_SELECTED,
  MQTT_* (7), MR_* (4), NAME_RESOLVED, PCP_REQUEST, PCP_RESPONSE, PEM_* (4), PERSIST_DOWN, RTSP_* (4), SA_PICKED,
  SERVER_CLOSED, SERVER_CONNECTED, SERVER_DATA, SERVER_INIT, TAP_REQUEST, USER_REQUEST, USER_RESPONSE, WS_* (8).
- Refusal messages (the "or" list is the set of profile types any one of which satisfies the event):

| Required (any of) | Events |
|---|---|
| HTTP or FASTHTTP | HTTP_REQUEST, ASM_REQUEST_BLOCKING/DONE/VIOLATION, ASM_RESPONSE_LOGIN/VIOLATION, ECA_REQUEST_ALLOWED/DENIED, IN_DOSL7_ATTACK, XML_CONTENT_BASED_ROUTING |
| HTTP | HTTP_REQUEST_DATA, HTTP_REQUEST_SEND, HTTP_REQUEST_RELEASE, HTTP_RESPONSE, HTTP_RESPONSE_DATA, HTTP_RESPONSE_CONTINUE, HTTP_RESPONSE_RELEASE, HTTP_DISABLED, HTTP_PROXY_REQUEST, HTML_COMMENT_MATCHED, HTML_TAG_MATCHED, REWRITE_REQUEST(_DONE), REWRITE_RESPONSE(_DONE), PING_REQUEST_READY, PING_RESPONSE_READY |
| HTTP or ACCESS | CATEGORY_MATCHED |
| ACCESS | ACCESS_ACL_ALLOWED, ACCESS_ACL_DENIED, ACCESS_POLICY_AGENT_EVENT, ACCESS_POLICY_COMPLETED, ACCESS_SESSION_STARTED, EPI_NA_CHECK_HTTP_REQUEST |
| CLIENTSSL or PERSIST | CLIENTSSL_CLIENTHELLO, CLIENTSSL_CLIENTCERT |
| CLIENTSSL | CLIENTSSL_HANDSHAKE, CLIENTSSL_DATA, CLIENTSSL_PASSTHROUGH, CLIENTSSL_SERVERHELLO_SEND |
| SERVERSSL or PERSIST | SERVERSSL_SERVERHELLO, SERVERSSL_HANDSHAKE |
| SERVERSSL | SERVERSSL_CLIENTHELLO_SEND, SERVERSSL_SERVERCERT, SERVERSSL_DATA |
| BOTDEFENSE | BOTDEFENSE_REQUEST, BOTDEFENSE_ACTION |
| SIP or SIPSESSION or SIPROUTER | SIP_REQUEST, SIP_REQUEST_SEND, SIP_RESPONSE, SIP_RESPONSE_SEND |
| DIAMETER or DIAMETERSESSION or DIAMETER_ENDPOINT | DIAMETER_INGRESS, DIAMETER_EGRESS |
| DIAMETERSESSION | DIAMETER_RETRANSMISSION |
| DNS | DNS_REQUEST, DNS_RESPONSE |
| STREAM | STREAM_MATCHED |
| others (one type each) | ADAPT_REQUEST_* → REQUESTADAPT; ADAPT_RESPONSE_* → RESPONSEADAPT; ANTIFRAUD_* → ANTIFRAUD; AUTH_* → AUTH; AVR_CSPM_INJECTION → AVR; CACHE_* → WEBACCELERATION; CLASSIFICATION_DETECTED → CLASSIFICATION; FIX_* → FIX; GENERICMESSAGE_* → GENERICMSG; GTP_* → GTP; HTTP_PROXY_CONNECT/RESPONSE → HTTP_PROXY_CONNECT; ICAP_* → ICAP; JSON_* → JSON; PROTOCOL_INSPECTION_MATCH → IPS; QOE_PARSE_DONE → QOE; RADIUS_AAA_* → RADIUS_AAA; SOCKS_REQUEST → SOCKS; SSE_RESPONSE → SSE; TDS_* → MSSQL |

Attach counts per stack: transport only (`tcp`, `udp`, `fastL4`, `tcp mqtt`) 59; `+http` 87; `+stream` 88;
`+bot-defense` 89; `+dns` 61; `+diameter` 61; `+sip` 63; `+clientssl` 93; `+clientssl +serverssl` 98; `+access` 93
(with http).

## Result: fires

58 distinct events fired across the stacks (per-stack lists in the results file and in the
[order evidence](irule-event-order-21.1.md)). Profile → events that fired **only because of** that profile:

| Profile added | Events it made fire |
|---|---|
| (none: tcp/udp/fastL4) | FLOW_INIT, CLIENT_ACCEPTED, LB_SELECTED, SA_PICKED, SERVER_CONNECTED, CLIENT_CLOSED, SERVER_CLOSED; CLIENT_DATA/SERVER_DATA with a collect (tcp) or always (udp, fastL4) |
| http | HTTP_REQUEST, HTTP_REQUEST_SEND, HTTP_REQUEST_RELEASE, HTTP_RESPONSE, HTTP_RESPONSE_RELEASE; *_DATA with `HTTP::collect` |
| clientssl / serverssl | CLIENTSSL_CLIENTHELLO, CLIENTSSL_HANDSHAKE (+ CLIENTSSL_DATA with `SSL::collect`); SERVERSSL_CLIENTHELLO_SEND, SERVERSSL_SERVERHELLO, SERVERSSL_SERVERCERT, SERVERSSL_HANDSHAKE (+ SERVERSSL_DATA) |
| http2 | no HTTP2-specific event exists in the 21.1 event set; HTTP_* fire per stream |
| websocket | WS_REQUEST, WS_RESPONSE, HTTP_DISABLED, WS_CLIENT_FRAME(_DONE), WS_SERVER_FRAME(_DONE) |
| stream (with a matching target) | STREAM_MATCHED |
| html (tag/comment raise-event rules) | HTML_TAG_MATCHED, HTML_COMMENT_MATCHED **and REWRITE_REQUEST, REWRITE_RESPONSE** |
| rewrite (uri-translation) | REWRITE_REQUEST, REWRITE_RESPONSE |
| request-log, oneconnect, httpcompression | none |
| bot-defense | BOTDEFENSE_REQUEST, BOTDEFENSE_ACTION |
| websecurity + `ASM::enable` of a blocking policy | ASM_REQUEST_DONE, ASM_REQUEST_BLOCKING |
| access (allow-only policy with an iRule-event agent) | ACCESS_SESSION_STARTED, ACCESS_POLICY_AGENT_EVENT, ACCESS_POLICY_COMPLETED, ACCESS_ACL_ALLOWED, ACCESS_SESSION_CLOSED |
| sip | SIP_REQUEST, SIP_REQUEST_SEND, SIP_RESPONSE, SIP_RESPONSE_SEND |
| mqtt | MQTT_CLIENT_INGRESS, MQTT_SERVER_INGRESS |
| diameter | DIAMETER_INGRESS, DIAMETER_EGRESS |
| dns | DNS_REQUEST, DNS_RESPONSE |
| LB outcome | LB_FAILED (empty pool, or member refused) |

### Accepted at attach but never fired here (59), and why

| Events | Reason |
|---|---|
| SERVER_INIT, USER_REQUEST, USER_RESPONSE, CONNECTOR_OPEN, TAP_REQUEST, NAME_RESOLVED, PERSIST_DOWN, LB_QUEUED, HTTP_REJECT, HTTP_RESPONSE_CONTINUE, HTTP_PROXY_REQUEST | Need a trigger not produced: no connection limit/queue (LB_QUEUED), no persistence record going down, no `RESOLV::lookup`, no explicit HTTP proxy, no `100 Continue`, no malformed request; SERVER_INIT/USER_* never fired on any TCP stack |
| CLIENTSSL_CLIENTCERT, CLIENTSSL_SERVERHELLO_SEND, CLIENTSSL_PASSTHROUGH | Client certificate not requested; ServerHello-send and passthrough did not fire with the default `clientssl` and `bnc4_cssl2` profiles |
| ACCESS2_POLICY_EXPRESSION_EVAL, ACCESS_PER_REQUEST_AGENT_EVENT, ACCESS_ACL_DENIED, ACCESS_SAML_* (4), EPI_NA_CHECK_HTTP_REQUEST | The allow-only access policy has no per-request policy, ACL, SAML or endpoint check |
| ASM_REQUEST_VIOLATION, ASM_RESPONSE_VIOLATION, ASM_RESPONSE_LOGIN | The blocking policy reported its violation through ASM_REQUEST_BLOCKING only; the own transparent Rapid-Deployment policy (`asm` stack) raised no ASM event at all (iRule events not enabled in it); no login page configured |
| ECA_REQUEST_ALLOWED/DENIED, IN_DOSL7_ATTACK, CATEGORY_MATCHED, XML_CONTENT_BASED_ROUTING, PING_REQUEST_READY, PING_RESPONSE_READY | Need an ECA/NTLM, DoS, URL-category, XML or ping-access profile (attach accepts them with http alone) |
| REWRITE_REQUEST_DONE, REWRITE_RESPONSE_DONE | Did not fire with the uri-translation rewrite profile or the html profile (portal mode needs APM portal access, not tried) |
| MQTT_CLIENT_DATA, MQTT_SERVER_DATA, MQTT_CLIENT_EGRESS, MQTT_SERVER_EGRESS, MQTT_CLIENT_SHUTDOWN | Plain `mqtt` profile: only *_INGRESS fired; the others need `MQTT::collect`, MQTT routing (MRF) or a broker-side shutdown |
| WS_CLIENT_DATA, WS_SERVER_DATA | Need `WS::collect` |
| MR_* (4), RTSP_* (4), IVS_ENTRY_*, L7CHECK_*, PCP_*, PEM_* (4) | Profile not configured (MRF, rtsp, ivs, l7check, pcp) or module not provisioned (PEM). PEM/AFM stacks are left to the coordinator after provisioning |

Events that never attached on any tested stack (profile not configured or module not provisioned): ADAPT_* (4),
ANTIFRAUD_* (2), AUTH_* (5), AVR_CSPM_INJECTION, CACHE_* (3), CLASSIFICATION_DETECTED, DIAMETER_RETRANSMISSION,
FIX_* (2), GENERICMESSAGE_* (2), GTP_* (6), HTTP_PROXY_CONNECT, HTTP_PROXY_RESPONSE, ICAP_* (2), JSON_* (6),
PROTOCOL_INSPECTION_MATCH, QOE_PARSE_DONE, RADIUS_AAA_* (4), SOCKS_REQUEST, SSE_RESPONSE, TDS_* (2).

## Static model vs measurement

### Checker tables (`events.tsv`, `hierarchy.tsv`)

- Column 3 of `events.tsv` (the attach profile list) predicted every attach verdict measured.
- Column 2 (the event's category, expanded through `hierarchy.tsv`) is **not** an attach or firing requirement:
  `WS_*` (category IP TCP HTTP WEBSOCKET) and `MQTT_*` (IP TCP MQTT) attach to a UDP-only virtual; `HTTP_REJECT`
  (IP TCP) attaches to `tcp` alone. Categories describe the command namespaces usable in the event, not where it can
  be attached.
- The checker tables say nothing about firing: STREAM_MATCHED needs a matching stream target, HTML_* need html rules,
  REWRITE_REQUEST/RESPONSE also fire under `html`, ASM_* need a policy that raises iRule events.

### Registry (`implied_profiles`, `transport`)

81 of 163 events differ from the checker's attach list. The measured attach verdicts side with the checker in every
case tested:

| Registry says | Measured | Events |
|---|---|---|
| implies ACCESS | attaches with no access profile | ACCESS2_POLICY_EXPRESSION_EVAL, ACCESS_PER_REQUEST_AGENT_EVENT, ACCESS_SAML_* (4), ACCESS_SESSION_CLOSED |
| implies FLOW | attaches and **fires** on every virtual | FLOW_INIT |
| implies MQTT / MR / RTSP / PCP / PEM / IVS_ENTRY / L7CHECK / NAME / TAP / CONNECTOR | attaches to any virtual (fires only with that profile) | MQTT_*, MR_*, RTSP_*, PCP_*, PEM_*, IVS_ENTRY_*, L7CHECK_*, NAME_RESOLVED, TAP_REQUEST, CONNECTOR_OPEN |
| implies HTTP + WS | attaches to tcp-only | WS_* (8) |
| implies HTTP | attaches to tcp-only | HTTP_REJECT |
| implies FASTHTTP or HTTP | requires HTTP only | HTTP_RESPONSE |
| implies ASM + HTTP | requires HTTP or FASTHTTP only (fires only with websecurity and a policy) | ASM_* (5) |
| implies ECA | requires HTTP or FASTHTTP | ECA_REQUEST_ALLOWED/DENIED |
| implies nothing | requires ACCESS | EPI_NA_CHECK_HTTP_REQUEST |
| implies HTML + HTTP / REWRITE + HTTP | requires HTTP; fires with html (REWRITE_REQUEST/RESPONSE fire with html too) | HTML_*, REWRITE_* |
| `transport: tcp` only | LB_SELECTED, SA_PICKED, CLIENT_DATA, SERVER_* fire on UDP; SIP_* on UDP | (side table in the order evidence) |

Registry-only names: the 13 events the 21.1 loader refuses ([event set](irule-event-set-21.1.md)) are still rows in
the registry; the checker tables carry AM_*, ANOMALY_REQUEST, CLIENT_LINE, SERVER_LINE, IKE_AUTH which the registry
does not (and which the loader also refuses or which were not in the loader set).

## Proposed registry changes (not made here)

1. Split the event row into **attach profiles** (hard: the `01071912` refusal list above, taken from the measured
   attach verdicts) and **fires with** (soft: the profile/configuration that makes it fire, from the fires table).
   `implied_profiles` today mixes the two.
2. FLOW_INIT: no profile gate, fires everywhere.
3. ACCESS2_POLICY_EXPRESSION_EVAL, ACCESS_PER_REQUEST_AGENT_EVENT, ACCESS_SAML_*, ACCESS_SESSION_CLOSED, WS_*, MQTT_*,
   MR_*, RTSP_*, HTTP_REJECT and the other "attach anywhere" events: attach profiles empty; keep the current profile as
   "fires with".
4. HTTP_RESPONSE attach = HTTP (not FASTHTTP); EPI_NA_CHECK_HTTP_REQUEST attach = ACCESS; ECA_* and ASM_* attach =
   HTTP or FASTHTTP; REWRITE_REQUEST/RESPONSE "fires with" = rewrite **or html**.
5. Transport: LB_*, SA_PICKED, CLIENT_*, SERVER_* and SIP_* also fire on UDP virtuals.

## Limits

One release and build; VE; PEM, AFM, AVR, DoS, SWG/URLDB, GTM and the message-routing profiles were not configured
(PEM/AFM to be run by the coordinator after provisioning). "Never fired" means not under the traffic sent here, not
impossible.
