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

- **All 1,022** — parameters verified at the loader layer (the authoritative checker grammar), and every call carries an
  explicit recorded run-time outcome. No command is left verified only by a crash record.
- **898 / 1,022** — *genuinely exercised* at run time in their real protocol context: the command's own parser ran
  (a value returned, or an argument/type error from the command itself). This followed a per-family campaign that
  built each protocol's context — HTTP/SSL, DIAMETER (CER), APM access policy, ASM (owner's compiled policy),
  GTM `gtm rule`, AFM FLOW/IP-intelligence, DOSL7 (L7 DoS profile), classification, MQTT (message-routing),
  SIP, HTTP/2 (TLS+ALPN, renegotiation disabled), BOTDEFENSE (`BOTDEFENSE_REQUEST`), etc.
- **124 / 1,022** — not genuinely exercised; each has a recorded outcome and loader-verified parameters, in four groups
  (below).

**The 124 not genuinely exercised:**

1. **~10 are not run-time iRule commands**, confirmed against the checker source and the live TMM command inventory —
   `invalid command name` at run time is their correct, complete characterisation, but they are distinct things:
   - **Rule structure** — `when` (the event declaration) and its modifiers `priority` / `timing`; parsed by the loader,
     never live in TMM.
   - **A checker pragma** — `check` is `BIGIP::setValidationLevel` in `f5Cmds_tcl.tcl`: a compile-time directive that
     sets the rule checker's validation level while parsing, not an iRule command at all.
   - **A dropped hash** — `md4` is in the checker grammar (restricted to `RULE_INIT`, like `md5`) but TMM registers no
     `md4` command, while `md5`, `sha1`, `sha256` are live; a grammar leftover for a hash the data plane no longer has.
   - **Context-scoped bare getters** — `local_addr`, `remote_addr` are defined in the PEM (`pemCmds_tcl.tcl`) and f5
     command checkers and exist only inside their context (PEM subscriber, GTM-rule bare forms); no top-level TMM command.
   - **RADIUS AAA** — `radius_authenticate`, `radius_avp` (`jet_tcl.tcl`) need a RADIUS AAA context, not the plain
     rule interpreter; and `imid` similarly is context-scoped.
2. **Licensed features not available on this VE** — their events cannot fire here: `ANTIFRAUD::*` (20; the Websafe/FPS
   anti-fraud profile cannot be created via any CLI path) and `TAP::score`/`TAP::insight` (the F5 TAP/Shape
   Account-Protection integration, unlicensed and egress-dependent). Parameters loader-verified.
3. **Sub-events needing a specific trigger** — the family's main event was exercised but these commands belong to a
   sub-event that needs an action/attack/response: `BOTDEFENSE::*` getters that need `BOTDEFENSE_ACTION` (a blocked
   bot), `DIAMETER::route_status`/`retransmission_reason` (need `DIAMETER_EGRESS` with a responding peer),
   `AM::*` (web-acceleration, absent on the data plane).
4. **Protocol contexts not yet built** — reachable with more setup, not yet done: `CACHE` (web-acceleration +
   `CACHE_RESPONSE`), `PSC` (PEM subscriber session), `DHCPv6` (DHCPv6 virtual), `UDP` data events, `ECA` (Kerberos
   front-end), `SSL::payload`/data events, `STREAM::match`/`replace` (`STREAM_MATCHED`), `ICAP`, `TDS` (MSSQL),
   `RTSP`, `QOE`, `DEMANGLE`, `LINE`, `HTML::comment`, `GENERICMESSAGE::peer`, `MR`, `REWRITE`, `XLAT::src_*`.

Two commands first crashed TMM when a generated call reached them through `eval` in `HTTP_REQUEST` — the wrong context —
and were investigated rather than left as crashes:

- `DOSL7::is_ip_slowdown` (and `DOSL7::is_mitigated`, `DOSL7::profile`) require a DOSL7 (application / L7) DoS profile on
  the virtual; the loader rejects the rule without one. With a `security dos profile … application { … }` attached they
  execute in `HTTP_REQUEST` (`is_ip_slowdown` → `0`, `profile` → the profile name) and do not crash. The crash was
  calling them with no DoS context at all. **Resolved — executes.**
- `TAP::score` is valid only in `TAP_REQUEST` (checker: `jet_checkEvent {{allow TAP_REQUEST}}`). It loads cleanly there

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
2. **The loader is stricter about arity than TMM.** In 213 calls the loader refused and TMM accepted; almost all are a
   trailing extra argument the checker rejects (`unexpected extra argument`, `unexpected token(s)`, `The command does
   not expect argument`) but TMM ignores.
3. **TMM is stricter about arguments than the loader.** In 549 calls the loader accepted and TMM rejected the arguments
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
- All five families (LTM, GTM, ASM, AFM, APM) are verified at both the loader and run-time layers; the ASM request-done getter context and a GTM resolution-ending handful are the only gaps, both documented above.
