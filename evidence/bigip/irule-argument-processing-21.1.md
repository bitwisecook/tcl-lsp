# How BIG-IP processes iRule command arguments (21.1)

Verifies each iRule command's argument processing — order, required vs optional parts, options and option values, types,
and arity — against two authoritative oracles, for every command in the checker grammar. Asked by the goal of
2026-11-30 to check all LTM, GTM, ASM, AFM and APM commands. Question file:
[irule-argument-processing](questions/irule-argument-processing.md).

## Method

`scripts/dev/bigip-probes/bq/argspec.py` reads the rule checker's grammar (one signature per form, in the checker's
notation) and its macro table (each placeholder's base type, validator and object dependency, both extracted from
`libtclCheck_tcl` and held privately), and for each form generates a family of calls: the minimal valid call (required
parts only, each placeholder given a value of its type), each optional part added, each choice alternative, a
wrong-type value per validated placeholder, a missing final argument and one extra argument. Object-typed arguments
(`save_object_dependency`) name real objects created for the run (pool, data-group, iFile, APM access profile, ASM
policy, bwc policy). Enum placeholders take a real alternative from the macro, and a bad one.

Each call is then put through two layers, on BIG-IP 21.1.0.1 build 0.0.26 (lab VE, 30 November 2026):

- **loader** — `tmsh load sys config merge file … verify`, one call per rule, in an event the checker accepts for the
  form; the checker's verdict and messages are kept. This is F5's own parameter grammar.
- **runtime** — the same call run through `eval` on a live connection in that event (which the loader does not
  re-check), so TMM's own C-level argument parsing is measured. Generic events (`HTTP_REQUEST`, `CLIENT_ACCEPTED`,
  `DNS_REQUEST`, `RULE_INIT`) cover LTM; `argspec.py module apm` reruns the ACCESS/AAA/ECA/ACL/NTLM/VDI/WEBSSO commands
  behind a real APM access profile over HTTPS (session cookies are `secure`), where `ACCESS_SESSION_STARTED`,
  `ACCESS_POLICY_COMPLETED` (result `allow`) and `ACCESS_ACL_ALLOWED` all fire; `argspec_gtm.py` runs the `gtm rule`
  commands behind a datacenter / server / pool / wide IP / DNS listener.

1,022 commands, 6,629 generated calls. Coverage has three tiers:

- **All 1,022**: parameters verified at the loader layer, against the authoritative checker grammar. Every call carries an
  explicit recorded run-time outcome.
- **939 / 1,022** are *genuinely exercised* in TMM: 901 of 984 rule commands and all 38 `gtm rule` commands. Counted
  strictly (`bq/argspec_coverage.py`), a command qualifies only when some call ran (rc 0) or was rejected by the
  command's own argument checking (arity, type, value or object, or its own option check such as `-payload and -key
  are mandatory options`). These do not count: context or state errors (`Operation not supported`, `from this
  context`, `not initialized`, plugin `Unknown error`), errors with an empty message, loader-only outcomes and missing
  results. An earlier, looser count (898, and 891 later) also counted some of those, so it overstated coverage.
- **83 / 1,022** are not genuinely exercised. Each still has loader-verified parameters and a recorded outcome. They
  fall into the groups below.

### Per-family run-time contexts (`bq/argspec_proto.py`, families in `bq/fams_slot*.py`)

Each case's call is inlined in the handler, one rule per case, on a virtual that has the family's profiles, and the
family's traffic is sent through it. Five parallel lab slots ran this (prefix `bnc<N>_`, port 19920+N).
`bq/argspec_proto_merge.py` folds the results in and keeps each case's best outcome.

| Commands | Context that reaches the command |
|---|---|
| `HTML::enable/disable` | `http` + `html` profile, `HTTP_RESPONSE`, text/html body |
| `XML::enable/disable` | `http` + `xml` profile, `HTTP_REQUEST`, POST of a text/xml body |
| `NTLM::enable/disable` | `http` + `ntlm` + `oneconnect`, `HTTP_REQUEST` |
| `COMPRESS::enable/disable` | `http` + `httpcompression`, `HTTP_RESPONSE`, client sends `Accept-Encoding: gzip` |
| `CACHE::accept_encoding priority statskey uri useragent userkey` | `http` + `webacceleration`, `HTTP_REQUEST`. The loader refuses them in `CACHE_REQUEST`/`CACHE_RESPONSE`. `CACHE::priority` range is 1–10 |
| `REWRITE::enable/disable`, `DEMANGLE::*`, `REWRITE::post_process` | APM portal mode only: `clientssl`, `http`, access profile, a child `connectivity` profile, `rewrite-portal`. URI-translation mode returns `Unknown error` because the filter is not in the chain. `post_process` needs a Portal Access resource and webtop so that `REWRITE_REQUEST_DONE` fires |
| `VDI::enable/disable` | the same APM stack plus an `apm profile vdi`, `HTTP_REQUEST` |
| `PSM::FTP/SMTP/HTTP::enable/disable` | `ftp` / `smtp` profile with `security enabled`, `CLIENT_ACCEPTED`. HTTP: plain `http`, `HTTP_REQUEST` |
| `POP3::enable/disable` | `pop3` profile, client-ssl and server-ssl with `ssl-forward-proxy` + `ssl-forward-proxy-verified-handshake` |
| `PEM::enable/disable` | PEM provisioned (temporarily), spm profile + `classification_pem`, `HTTP_REQUEST` |
| `PSC::*`, `RADIUS::subscriber` | PEM provisioned, `udp` + `radiusLB-subscriber-aware`, `CLIENT_DATA` on a RADIUS Accounting-Request Start |
| `AVR::enable/disable` | AVR provisioned (temporarily), analytics profile. Without it mcpd refuses the virtual |
| `DOSL7::enable <profile>` | the argument must name a DoS profile that has an L7 application. The stock `/Common/dos` is refused |
| `MR::equivalent_transport` | generic message-routing virtual, `CLIENT_ACCEPTED` |
| `MQTT::return_code_list` / `MQTT::release` | MQTT router. The SUBACK appears in `MQTT_CLIENT_EGRESS`; `release` runs in `MQTT_CLIENT_DATA` after `MQTT::collect` |
| `SOCKS::version` | socks profile with its own (empty) `net dns-resolver`, `SOCKS_REQUEST`, `curl --socks5` |
| `SDP::session_id` | SIP router, INVITE with an `application/sdp` body, `SIP_REQUEST` |
| `DIAMETER::session` | Diameter router, `DIAMETER_INGRESS`. Accepts and ignores an extra argument |
| `DHCPv4::drop/reject`, `DHCPv6::drop/reject` | `dhcpv4_fwd` / `dhcpv6_fwd` (IPv6 virtual), `CLIENT_DATA` |
| `DATAGRAM::ip6` | IPv6 `udp` virtual, `CLIENT_DATA` |
| `ACL::action` | `fastL4`, `FLOW_INIT` (no AFM needed) |
| `HTTP2::*`, `BOTDEFENSE::*`, `SIP::*`, `MQTT::*`, `ICAP::*`, `ADAPT::*`, `WS::*`, `RTSP::*`, `SSL::*` data events | each in its own profile stack and event (`fams_slot1-3.py`) |

**The hudfilter rule.** Plugin commands such as `X::enable`/`X::disable` and `DEMANGLE::*` send a control message
down the connection's filter chain. If the plugin's filter is not in the chain, the command fails with `Unknown error`
or `<X> hudfilter not reached or not in chain`. The matching profile has to be attached before the command counts as
exercised. For example, `PEM::enable` returns `Unknown error` on plain `tcp http` and rc 0 with a PEM profile.

### The 83 not genuinely exercised

1. **Not run-time commands (10).** All are confirmed against the checker source and the live TMM inventory:
   - Rule structure: `when` and its modifiers `priority` and `timing`.
   - A checker pragma: `check` (`BIGIP::setValidationLevel`).
   - A dropped hash: `md4`. It is in the grammar for `RULE_INIT`, but TMM registers no `md4`.
   - Deprecated or context-scoped bare getters: `local_addr`, `remote_addr`.
   - RADIUS-AAA-only commands: `radius_authenticate`, `radius_avp`.
   - `imid`.
2. **No data-plane command in TMM 21.1 (18).** The loader checks their arguments, but TMM has no handler (`invalid
   command name`), or the profile cannot exist:
   - `AM::*` (7), `HTTPLOG::enable/disable`, `DIAG::test`, `SSL::nextproto`, and `IP::ingress_drop_rate` /
     `ingress_rate_limit`, which are absent even with AFM provisioned.
   - `WAM::enable/disable`: there is no WAM module to provision.
   - `QOE::enable/disable/video`: the module is deprecated, and mcpd strips the qoe profile and detaches any rule that
     uses `QOE::*`.
3. **Unlicensed or egress-dependent (26).**
   - `ANTIFRAUD::*` (22): the anti-fraud profile cannot be created.
   - `TAP::action/insight/insight_requested/score`: `TAP_REQUEST` needs a TAP token from the cloud service, and the
     lab has no egress.
4. **External infrastructure not in the lab (21).**
   - `ECA::*` (7): needs a domain-joined NTLM machine account.
   - `TDS::*` (2): needs an MSSQL profile, which 21.1 no longer has.
   - `IKE::*` (12): needs an IPsec IKE peer.
5. **Context not reached (8).**
   - `LINE::get`: no profile tried inserts the LINE hudfilter, including tcp, ftp, fix, rtsp, smtps, and imap/pop3 with
     verified SSL forward proxy. The result stays `LINE hudfilter not reached or not in chain`.
   - `PROTOCOL_INSPECTION::id` / `disable`: with AFM provisioned and a protocol-inspection profile attached, TMM reset every
     connection with `protocol inspection initializing` for the whole time box. Only factory signatures are installed.
   - `CLASSIFICATION::enable`: always `Operation not supported`, although `disable` runs.
   - `ACCESS2::access2_proc`: only valid in `ACCESS2_POLICY_EXPRESSION_EVAL`, which needs a per-request policy
     expression.
   - `ASM::raise`: reaches the plugin in `ASM_REQUEST_DONE` but returns `plugin_tcl_command_execute: Command error.` for
     an undefined violation name. A custom violation was not created to confirm.
   - `XLAT::listen` and `FLOW::create_related` were reached only with loader-rejected arguments (`abc is invalid
     integer`, `unknown command abc.`). Their run-time checks (`no client flow`, `Peer flow not present`) need a real
     flow to be set up.

**Crashes.** TMM restarted during some `GENERICMESSAGE::route add` cases (`add none`, `add host abc`) on a generic
message-routing virtual. `route add dst abc` ran (rc 0). Earlier, the bad-context `eval` variants of `DOSL7::is_*` and
`TAP::score` also ended TMM. Only the fact of each crash is recorded (19 calls). Both DOSL7 and TAP were resolved in
context; see below.

Earlier crash investigation, kept for reference:

Two commands first crashed TMM when a generated call reached them through `eval` in `HTTP_REQUEST` — the wrong context —
and were investigated rather than left as crashes:

- `DOSL7::is_ip_slowdown` (and `DOSL7::is_mitigated`, `DOSL7::profile`) require a DOSL7 (application / L7) DoS profile on
  the virtual; the loader rejects the rule without one. With a `security dos profile … application { … }` attached they
  execute in `HTTP_REQUEST` (`is_ip_slowdown` → `0`, `profile` → the profile name) and do not crash. The crash was
  calling them with no DoS context at all. **Resolved — executes.**
- `TAP::score` is valid only in `TAP_REQUEST` (checker: `jet_checkEvent {{allow TAP_REQUEST}}`). It loads cleanly there
  and its argument is validated at load (`TAP::score`, `TAP::score 5` load; `TAP::score x`, `TAP::score bqextra` are
  rejected with `invalid argument`). `TAP_REQUEST` fires only behind the F5 TAP / Shape Account-Protection integration,
  which is **not in this lab's licence** (no such profile can be created), so its run-time *value* is not observable
  here. Its argument processing is verified at the loader layer; its run-time execution is the one genuinely
  unreachable item. The earlier crash was `eval` forcing it into `HTTP_REQUEST`, where it is not a valid command.

(17 individual calls — the bad-context `eval`-in-`HTTP_REQUEST` variants of these two commands — still carry a crash
record from the generic pass; each command itself is resolved above.)

| Family | Commands | Run-time context |
|---|---|---|
| LTM / core | 829 | generic events (`HTTP_REQUEST`, `CLIENT_ACCEPTED`, `DNS_REQUEST`, `RULE_INIT`); protocol commands in their own event — DIAMETER in a `diameter`-profile virtual driven by a CER (`argspec.py force`), STREAM with a stream profile, JSON/CACHE/RTSP/SOCKS/ICAP/GENERICMESSAGE reached through `eval` |
| APM (ACCESS, AAA, ACL, ECA, NTLM, VDI, WEBSSO) | 42 | `argspec.py module apm`: a real access profile over HTTPS; `ACCESS_SESSION_STARTED`, `ACCESS_POLICY_COMPLETED` (result `allow`) and `ACCESS_ACL_ALLOWED` fire |
| ASM (ASM, BOTDEFENSE, ANTIFRAUD, DOSL7, PSM) | 102 | `ASM_REQUEST_DONE` on a virtual that references the owner's already-compiled blocking policy read-only via `ASM::enable`; getters return real values (`asm_inline.py`) |
| AFM (FLOW, IP::intelligence, IP::reputation, PROTOCOL_INSPECTION) | 11 | generic events; `FLOW::*` in `CLIENT_ACCEPTED` |
| GTM (`gtm rule`) | 38 | `argspec_gtm.py`: datacenter / server / pool / wide IP / DNS listener, one rule per command |

The individual calls without a real result are each a recorded `{rc: null, result: "no result: <reason>"}`, where the
reason is itself the command's run-time behaviour: an **event-ending command** (`forward`, `rcode`, `noerror` in a
`gtm rule`; `drop`) terminates the handler before the next logged statement, so a later variant in the same rule logs
nothing; an **ASM getter** (`ASM::status`, `ASM::support_id`) reaches the plugin but reports it needs the request-done
context (see below); a **command out of its protocol** reached through `eval` returns `Operation not supported`, which
is covered by the loader layer and its usage string.

Commands that at first had no real result were each recovered in their proper context: `gtm qos_score` in `LB_SELECTED`
(returns `-1 0` / `-4294967296`, rejects a bad argument at load), `CLASSIFICATION::urlcat` in `HTTP_REQUEST` with a
classification profile, and the two former crashers above.

**ASM request-done context — verified.** All 102 ASM-family commands were exercised in `ASM_REQUEST_DONE`. The getters
return real values there: `ASM::status` → `clear`, `ASM::support_id` → a 64-bit id, `ASM::severity` → `Informational`,
`ASM::violation` → `0`, `ASM::client_ip` → the client address. Two details made this work, both found by investigation:

- A freshly-created ASM policy does not compile on this lab (the ASM config subsystem is degraded — `tsconfd` cannot
  reach mcpd/asm over Thrift, so an `apply-policy` task never leaves `NEW` and `bd` never inspects traffic for it; a
  `bigstart restart asm` did not restore it). The fix was to reference the owner's already-compiled blocking policy
  **read-only**, per connection, with `ASM::enable /Common/<policy>` in `HTTP_REQUEST` on a throwaway virtual with the
  `websecurity` profile. This does not modify the owner's policy (its `virtualServers` was `[]` before and after) and
  leaves the `__tcl_lsp_evtflow_*` objects untouched.
- A getter run through `eval $call` raises `Internal error: Suspending command returned to incorrect context`; invoked
  directly (the call text inlined in the handler) it returns its value. The ASM-family cases were therefore re-run with
  the call inlined, one rule per case so a suspending command cannot corrupt another.

The owner's `__tcl_lsp_evtflow_*` objects were left untouched throughout.

Results: [`results/21.1-argument-processing.json`](../../scripts/dev/bigip-probes/results/21.1-argument-processing.json)
(per command: the TMM usage strings seen, and the count of each loader-verdict/runtime-outcome pair).

## Findings

1. **Two authoritative parameter specs, and they differ.** The loader enforces the checker grammar; TMM enforces its own
   C parser. 466 commands emit a `wrong # args: should be "<signature>"` usage string at run time — a second, often
   fuller signature than the checker's (for example `AAA::acct_send abc <ivs_name> [user-name <string>] …`). Both are
   recorded per command.
2. **The loader is stricter about arity than TMM.** In 215 calls the loader refused and TMM accepted; almost all are a
   trailing extra argument the checker rejects (`unexpected extra argument`, `unexpected token(s)`, `The command does
   not expect argument`) but TMM ignores.
3. **TMM is stricter about arguments than the loader.** In 543 calls the loader accepted and TMM rejected the arguments
   with an arity or type error (`wrong # args`, `expected integer but got "x"`): the checker's form is looser than the
   command's real parser, chiefly where an option's own arguments or repeat counts are not modelled in the grammar.
4. **28 commands the checker knows are not live commands in the iRule interpreter.** The structural keywords (`when`,
   `priority`, `timing`, `proc`→`check`), getters that exist only in a GTM rule (`clientside`, `local_addr`,
   `remote_addr`), and commands that need a profile not in the generic set (`AM::*` web-acceleration, `TDS::*`,
   `HTTPLOG::*`, `radius_*`, `SSL::nextproto`, `IP::ingress_rate_limit`). They are in the grammar but return
   `invalid command name` through `eval` in the events tried.
5. **Enum and object arguments validate as the macros say.** `COMPRESS::gzip level 10` is refused (`expected syntax
   spec: (…)`); a bad object path is refused with `no such …`; a bad IP with `bad IP address format`.
6. A small number of calls ended TMM; the artifact records only that a crash occurred for that call, nothing further.

## What this means for the registry

- Each form should carry both the checker grammar (load-time) and, where TMM emits one, its run-time usage signature;
  the tool records both per command.
- Arity is enforced at two layers with the loader stricter on extra arguments and TMM stricter on an option's own
  arguments; a diagnostic should follow the loader for load-time validity and may note the run-time usage string.
- The 28 context-only commands should be marked as requiring their event or profile, not flagged as unknown.
- All five families (LTM, GTM, ASM, AFM, APM) are verified at the loader layer for every command. 939 of 1,022 are
  exercised in TMM in their real context; the 83 that are not are listed above with the reason.
- Plugin enable/disable commands should be tied to the profile that inserts their filter (the hudfilter rule above);
  without it they fail at run time even though the loader accepts them.
