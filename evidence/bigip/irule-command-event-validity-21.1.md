# iRule command × event validity on 21.1: checker tables, loader and registry reconciled

Measured and compared on 2 December 2026 against BIG-IP 21.1.0.1 build 0.0.26 (VE lab guest on `tank`). Serves the
per-event command availability part of [event-and-profile-authority](questions/event-and-profile-authority.md) and
[command-event-compile-matrix](questions/command-event-compile-matrix.md).

## Sources

| Source | What it is | Where |
|---|---|---|
| Checker tables | F5's rule-checker constraints evaluated offline for every event × bare command (`open-questions/irule-oracle.tcl`): `valid`, `invalid`, `invalid-warn`, plus an attach-time profile dependency | `irule-model-21.1.0.1-0.0.26/oracle.tsv`, kept **outside** the repository (derived from F5 source) |
| Loader matrix | Measured: the bare command inside `if {0} { … }` in `when EVENT`, loaded on the appliance (2026-11-20) | `scripts/dev/bigip-probes/results/21.1-event-matrix.json` |
| Registry | What the LSP believes: `legal_events` per command from `cargo run -p tcl-registry --example dump_irules_surface` at the `work` checkout of 2 December 2026 | (dumped for this comparison) |

Comparison script: `scripts/dev/bigip-probes/bq/event_validity_reconcile.py`; report (counts, per-command and per-event
groupings, every disagreeing cell): `scripts/dev/bigip-probes/results/21.1-command-event-validity.json`. To keep the
checker tables out of the repository, the report carries the checker's verdict only for the cells where it disagrees
with the loader, and otherwise only whether a cell has a checker profile dependency.

Spot checks on the appliance: `scripts/dev/bigip-probes/bq/event_validity_spot.py`, results
`scripts/dev/bigip-probes/results/21.1-command-event-validity-spot.json`.

## Result: counts

Cells compared: the 931 commands present in all three sources × the 158 events of the loader matrix = **147,098**.
(The checker has 1,068 command names; 137 are not in the loader matrix — namespace entries and names the 21.1 schema
does not list.)

| Checker | Loader | Registry | Cells |
|---|---|---|---|
| valid | valid | legal | 76,880 |
| valid | valid | illegal | 7,848 |
| invalid | invalid | illegal | 42,403 |
| invalid | invalid | legal | 18,448 |
| invalid-warn | invalid-warn | legal | 426 |
| invalid-warn | invalid-warn | illegal | 1,074 |
| invalid | invalid-warn | illegal | 10 |
| invalid | valid | legal | 8 |
| invalid-warn | invalid | legal | 1 |

- **Checker vs loader: 147,079 agree, 19 disagree** (the earlier model build reported the same figure).
- **Registry vs loader: 27,381 disagree** (18.6 %):
  - **18,449** cells the registry calls legal that the loader **refuses** (`command is not valid in current event
    context`) — the LSP would miss a load error. 663 commands. Largest namespaces: IKE 1,824, RTSP 1,350, JSON 1,323,
    TCP 1,121, SSL 1,094, ACCESS 893, core 691, CACHE 667, WS 641, XLAT 600, RADIUS 595, UDP 557, ADAPT 547,
    ANTIFRAUD 518, HTTP 504, DIAMETER 481, STREAM 457. Largest events: RULE_INIT 327, SSE_RESPONSE 230,
    PING_RESPONSE_READY 224, PING_REQUEST_READY 221, HTTP_DISABLED 173, HTTP_PROXY_RESPONSE 173, HTTP_PROXY_CONNECT 172,
    HTTP_REJECT 172. Examples on common events: `HTTP::host`/`method`/`path`/`query`/`uri` in HTTP_RESPONSE,
    `HTTP::path` in SERVER_CONNECTED, `HTTP::status` in HTTP_REQUEST_SEND, `LB::reselect` and `LB::bias` almost
    everywhere (151/133 events), `SSL::cert` and 15 other `SSL::` getters in CLIENT_ACCEPTED, `JSON::*` outside JSON
    events, `TCP::rt_metrics_timeout` (134 events), `SSL::profile` (150), `redirect` and the legacy `http_*` commands
    (93–96 events).
  - **7,397** cells the registry calls illegal that the loader accepts and the checker gives an **attach-time profile
    dependency** (the registry folds the dependency into legality). 313 commands, mostly on the global events
    (PERSIST_DOWN 312, NAME_RESOLVED 291, LB_FAILED 279, LB_QUEUED 276, LB_SELECTED 273, RULE_INIT 245). Examples:
    `CLASSIFICATION::*`, `SSL::collect` (135 events), `HTTP2::*`, `ASM::enable/disable`, `DNS::query/rr`,
    `HTTP::method` in SERVER_CONNECTED (dependency FASTHTTP).
  - **1,535** cells the registry calls illegal that the loader accepts with **no** dependency. 62 commands:
    REWRITE 277, PSM 202, FLOW 180, core 172 (`imid`, `urlcatquery`), SSE 156, LB 149 (`LB::enable_decisionlog`),
    URI 102 (`URI::query`), WAM 101, ACCESS 46, DATAGRAM 37.

### The 19 checker/loader disagreements

| Event | Command | Checker | Loader (bare) | Registry |
|---|---|---|---|---|
| CLASSIFICATION_DETECTED, DIAMETER_RETRANSMISSION, RADIUS_AAA_ACCT_REQUEST, RADIUS_AAA_AUTH_REQUEST | `ACCESS::session` | invalid | valid | legal |
| RULE_INIT | `COMPRESS::method` | invalid | invalid-warn | illegal |
| ACCESS_ACL_DENIED, ACCESS_SAML_AUTHN, BOTDEFENSE_ACTION, GTP_PRIME_INGRESS, HTTP_REQUEST_DATA, HTTP_REQUEST_SEND, IVS_ENTRY_REQUEST, RTSP_REQUEST_DATA, SIP_RESPONSE_SEND | `DIAMETER::retry` | invalid | invalid-warn | illegal |
| CLIENTSSL_CLIENTHELLO | `SSL::alpn` | invalid-warn | invalid | legal |
| RULE_INIT | `close`, `priority`, `proc`, `timing` | invalid | valid | legal |

## Spot checks on the appliance (34 cells)

Loader: each cell alone, `when EVENT { if {0} { CALL } }`, loaded for real (and deleted) so that warnings show.
Run time: the call executed under `catch` in that event on a virtual from the [event-order](irule-event-order-21.1.md)
stacks (`tcp-http`, `tcp-clientssl-http`, `http2`); a call the loader refuses literally was run as
`eval [list CMD ARGS]`, which the loader does not see. `valid` = loads silently, `invalid-warn` = loads with
"The following errors were not caught before … badEventContext", `invalid` = `command is not valid in current event
context`, `invalid-scope` = `command is not valid in the current scope`.

| Event | Call | Disagreement | Loader now | Run time (rc / result) |
|---|---|---|---|---|
| HTTP_RESPONSE | `HTTP::host` | reg legal / loader invalid | invalid | 1 `ERR_ARG` |
| HTTP_RESPONSE | `HTTP::method` | same | invalid | 1 `ERR_ARG` |
| HTTP_RESPONSE | `HTTP::path` | same | invalid | 1 `ERR_ARG` |
| HTTP_RESPONSE | `HTTP::query` | same | invalid | 1 `ERR_ARG` |
| SERVER_CONNECTED | `HTTP::path` | same | invalid | 1 `Invalid context` |
| HTTP_REQUEST_SEND | `HTTP::status` | same | invalid | 1 `ERR_ARG` |
| HTTP_REQUEST | `HTTP::retry {GET / …}` | same | invalid | 0 (and the request then failed: curl 000) |
| HTTP_REQUEST | `LB::reselect` | same | invalid | 0 |
| CLIENT_ACCEPTED | `SSL::cert count` | same | invalid | 1 `SSL hudfilter not reached or not in chain` |
| CLIENT_ACCEPTED | `SSL::is_renegotiation_secure` | same | invalid | 1 same |
| HTTP_REQUEST | `JSON::root` | same | invalid | 1 `cannot find JSON cache` |
| LB_SELECTED | `DNS::tsig exists` | same | invalid | 1 `DNS commmand not allowed outside DNS events.` |
| CLIENT_ACCEPTED | `URI::query "/a?b=1&c=2" c` | reg illegal / loader valid | valid | 0 `2` |
| LB_SELECTED | `URI::query "/a?b=1&c=2" b` | same | valid | 0 `1` |
| HTTP_REQUEST | `FLOW::priority` | same | **invalid-warn** | 0 `3` |
| HTTP_REQUEST | `SSE::field get data` | same | valid | 1 `Operation not supported` (no SSE profile) |
| SERVER_CONNECTED | `LB::enable_decisionlog` | same | valid | 0 |
| CLIENT_ACCEPTED | `REWRITE::disable` | same | **invalid-warn** | 1 `Unknown error` (no rewrite profile) |
| LB_SELECTED | `imid` | same | valid | 1 `invalid command name "imid"` |
| LB_SELECTED | `FLOW::this` | same | valid | 0 (flow tuple) |
| LB_SELECTED | `DATAGRAM::ip tos` | same | valid | 0 |
| SERVER_CONNECTED | `HTTP::method` | reg illegal / loader valid / dep FASTHTTP | valid | **attach refused** on tcp+http: `HTTP::method in rule (…) requires an associated FASTHTTP profile` |
| CLIENT_ACCEPTED | `HTTP::payload length` | dep HTTP/ICAP | valid | 1 `Operation not supported` |
| HTTP_REQUEST | `SSL::sessionsecret` | dep CLIENTSSL/SERVERSSL/PERSIST | valid | 0 (empty) |
| CLIENT_ACCEPTED | `HTTP2::version` | dep HTTP2 | **invalid-warn** | 1 `Operation not supported` |
| HTTP_REQUEST | `HTTP2::active` | control (all agree) | valid | 0 `1` |
| CLIENTSSL_CLIENTHELLO | `SSL::alpn` | checker warn / loader invalid / reg legal | invalid | **0 `h2`** |
| CLASSIFICATION_DETECTED | `ACCESS::session sid` | checker invalid / loader valid | valid | not run (no classification profile) |
| HTTP_REQUEST_DATA | `DIAMETER::retry 1` | checker invalid / loader warn | **invalid** (warning plus a hard context error once an argument is given) | not run |
| RULE_INIT | `COMPRESS::method prefer gzip` | checker invalid / loader warn | invalid-warn (`command is not valid in RULE_INIT`) | not run |
| RULE_INIT | `close $c` | checker invalid / loader valid | valid | not run |
| RULE_INIT | `proc` | checker invalid / loader valid | **invalid-scope** | — |
| RULE_INIT | `timing` | same | **invalid-scope** | — |
| RULE_INIT | `priority` | same | **invalid-scope** | — |

## What the spot checks show

- **The loader matrix agrees with the loader** on every re-checked cell where its verdict is an event-context verdict.
  Three cells the bare matrix called `valid` are refused for a different reason it did not record: `proc`, `timing`
  and `priority` inside a RULE_INIT body are scope errors (the checker's `invalid` is right). `DIAMETER::retry` is only
  `invalid-warn` bare; with an argument it is a hard `invalid` in HTTP_REQUEST_DATA (the checker is right).
- **Registry-legal / loader-invalid cells are real load errors**: all 12 checked refuse to load. At run time (reached
  through `eval`) 9 of 12 fail (`ERR_ARG`, `Invalid context`, `hudfilter not reached`, `cannot find JSON cache`,
  `DNS commmand not allowed outside DNS events`); `LB::reselect` and `HTTP::retry` return 0 in HTTP_REQUEST, and
  `SSL::alpn` returns `h2` in CLIENTSSL_CLIENTHELLO, so for those three the loader is stricter than TMM.
- **Registry-illegal / loader-valid cells without a dependency load**, but three load only with the "not caught
  before" warning (`FLOW::priority`, `REWRITE::disable` in CLIENT_ACCEPTED, `HTTP2::version` in CLIENT_ACCEPTED), and
  at run time half of the sample errors because the profile is absent (`SSE::field`, `REWRITE::disable`) or the
  command does not exist in TMM (`imid`). Pure utilities (`URI::query`, `FLOW::this`, `DATAGRAM::ip`,
  `LB::enable_decisionlog`, `FLOW::priority`) work.
- **Profile dependencies are enforced at attach**, not at load: `HTTP::method` in SERVER_CONNECTED loads but its
  rule cannot be attached to a `tcp http` virtual (it needs FASTHTTP).

## Proposed registry changes (not made here)

1. Replace per-command `legal_events` with the measured loader matrix (bare and per-subcommand) as the source of load
   errors: it removes the 18,449 false negatives. Keep the "loads with warning" (`invalid-warn`, 1,500 cells) as a
   separate warning level, as the loader does.
2. Keep attach-time dependencies separate from legality (7,397 cells): a command whose dependency the virtual lacks is
   an attach error, diagnosable only when the virtual's profiles are known; without that context it should not be an
   event-context error.
3. Make the 1,535 registry-illegal / loader-valid cells legal, with a lower-severity "requires profile X at run time"
   note where the run-time result needs a profile (`SSE::*`, `REWRITE::*`, `PSM::*`, `WAM::*`), and drop `imid`
   (loads, but `invalid command name` in TMM 21.1).
4. RULE_INIT: `proc`, `timing`, `priority` are scope errors there; `close` is accepted.
5. Note the three cells where TMM is more permissive than the loader (`LB::reselect`, `HTTP::retry` in HTTP_REQUEST;
   `SSL::alpn` in CLIENTSSL_CLIENTHELLO): the loader verdict still governs, since such a rule cannot be loaded.

## Limits

- The loader matrix and the checker tables cover bare commands; argument forms are only covered where the
  [subcommand matrix](irule-subcommand-event-matrix-21.1.md) instantiated them. The spot checks are 34 cells chosen
  by hand from the disagreement classes, not a random sample.
- Run-time results depend on the virtual's profiles: the `tcp-http` spot-check virtual had no SSE, rewrite,
  classification or FASTHTTP profile.
- The registry dump is of the 2 December 2026 checkout; registry changes after it are not reflected.
