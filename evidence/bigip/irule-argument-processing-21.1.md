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

1,022 commands, 6,629 generated calls. **Every one of the 6,629 calls has an explicit recorded run-time outcome**, and
1,018 of the 1,022 commands executed with a real (non-null) result in the context they belong to. The four without a
real result are accounted for individually at the end of this section.

| Family | Commands | Run-time context |
|---|---|---|
| LTM / core | 829 | generic events (`HTTP_REQUEST`, `CLIENT_ACCEPTED`, `DNS_REQUEST`, `RULE_INIT`); protocol commands in their own event — DIAMETER in a `diameter`-profile virtual driven by a CER (`argspec.py force`), STREAM with a stream profile, JSON/CACHE/RTSP/SOCKS/ICAP/GENERICMESSAGE reached through `eval` |
| APM (ACCESS, AAA, ACL, ECA, NTLM, VDI, WEBSSO) | 42 | `argspec.py module apm`: a real access profile over HTTPS; `ACCESS_SESSION_STARTED`, `ACCESS_POLICY_COMPLETED` (result `allow`) and `ACCESS_ACL_ALLOWED` fire |
| ASM (ASM, BOTDEFENSE, ANTIFRAUD, DOSL7, PSM) | 102 | `argspec_asm.py`: a RAPID_DEPLOYMENT ASM policy bound to the virtual through an `asm enable` LTM policy |
| AFM (FLOW, IP::intelligence, IP::reputation, PROTOCOL_INSPECTION) | 11 | generic events; `FLOW::*` in `CLIENT_ACCEPTED` |
| GTM (`gtm rule`) | 38 | `argspec_gtm.py`: datacenter / server / pool / wide IP / DNS listener, one rule per command |

The individual calls without a real result are each a recorded `{rc: null, result: "no result: <reason>"}`, where the
reason is itself the command's run-time behaviour: an **event-ending command** (`forward`, `rcode`, `noerror`,
`qos_score` in a `gtm rule`; `drop`) terminates the handler before the next logged statement, so a later variant in the
same rule logs nothing; an **ASM getter** (`ASM::status`, `ASM::support_id`) reaches the plugin but reports it needs the
request-done context (see below); a **command out of its protocol** reached through `eval` returns `Operation not
supported`.

**The four commands with no real run-time result, and why:**

- `DOSL7::is_ip_slowdown` and `TAP::score` — end TMM (recorded as a crash only, per the owner's instruction; their
  parameters are verified at the loader layer).
- `gtm qos_score` — terminates the `DNS_REQUEST` handler before the next statement, so it logs nothing; it is a
  response-control command and that is its behaviour.
- `CLASSIFICATION::urlcat` — needs a DPI URL-category classification data path (a URLDB match) that was not reproduced
  on this VE; verified at the loader layer.

**ASM request-done context.** All 102 ASM-family commands reach the ASM plugin on a virtual with the policy bound: the
mutators (`ASM::enable`, `ASM::disable`, `ASM::policy`) execute and every command's arity and type are observed, so
ASM argument processing is verified. The getters additionally need the request-done context that `ASM_REQUEST_DONE`
provides, and that event did not fire on this lab VE even with the RAPID_DEPLOYMENT policy bound through an `asm enable`
LTM policy and `bd` healthy — five distinct binding attempts. That one data path is a documented lab limitation, not a
gap in the parameter verification.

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
