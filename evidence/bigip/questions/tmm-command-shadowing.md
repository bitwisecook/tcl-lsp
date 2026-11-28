# Which F5-provided and Tcl commands can a rule replace in TMM, how far does the replacement reach, and can it be undone?

- **Status:** answered on 21.1
- **Asked by:** the owner, 2026-11-28, following the XC request's `proc HTTP::path` case (`experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md`)
- **Waiting on it:** a new diagnostic for run-time `proc`/`rename` of a provided command; `tcl_bigip::hud_chain` and the simulator (they assume natives are fixed); the XC translator's source owners
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

A rule cannot declare `proc HTTP::path` at the top level (`namespace is not allowed in proc name`), yet the same proc created at run time replaced the native getter for every rule on the appliance. Code that builds helpers dynamically can silently break other rules.

## What is needed

Top-level procs with colliding names; run-time `proc`, `namespace eval … proc`, `rename` wrap and `rename … {}` of a protocol command, a core iRules command, a Tcl builtin and an `IP::` getter; reach across rules and TMMs; persistence after rule deletion; undo without restart; the same for scriptd.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Top-level rule procs named `log`, `pool`, `b64encode`, `lsearch`, `string` do not shadow natives (`call` reaches the proc). `call NAME` with no arguments to a proc whose formal is `args` fails (`wrong # args: should be "call NAME <args>"`). | [shadow-a-top-level-proc-log](../../tcl/bigip-bq-shadow-a-top-level-proc-log.md) · [shadow-a-top-level-proc-lsearch](../../tcl/bigip-bq-shadow-a-top-level-proc-lsearch.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Run-time `proc ::HTTP::uri` inside one request replaces the getter at once (the same literal call after it returns the proc's value) and only on that TMM; other TMMs keep the native. | [shadow-b1-one-tmm-request](../../tcl/bigip-bq-shadow-b1-one-tmm-request.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | From `RULE_INIT` (every TMM): a `rename` wrap of `HTTP::host`, `rename ::b64encode {}`, `proc ::lsearch`, and `namespace eval ::IP { proc client_addr }` all take effect in every rule loaded before or after, and all persist after every shadowing rule is deleted. A new rule with a literal `b64encode` still loads and fails at run time. | [shadow-b2-rename-wrap-host](../../tcl/bigip-bq-shadow-b2-rename-wrap-host.md) · [shadow-b3b-literal-after-delete](../../tcl/bigip-bq-shadow-b3b-literal-after-delete.md) · [shadow-b4-tcl-builtin-lsearch](../../tcl/bigip-bq-shadow-b4-tcl-builtin-lsearch.md) · [shadow-b5-namespace-eval-ip](../../tcl/bigip-bq-shadow-b5-namespace-eval-ip.md) · [shadow-b6-after-rules-deleted](../../tcl/bigip-bq-shadow-b6-after-rules-deleted.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Renaming the saved native back restores `HTTP::host`. Deleting a replacement proc for a native that was overwritten (not renamed away) leaves no command at all (`invalid command name "HTTP::uri"`, `lsearch`, `IP::client_addr`); only `bigstart restart tmm` restored them. | [shadow-b7b-after-restore](../../tcl/bigip-bq-shadow-b7b-after-restore.md) · [shadow-99-after-tmm-restart](../../tcl/bigip-bq-shadow-99-after-tmm-restart.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | First observation: `proc ::HTTP::path` created in `RULE_INIT` or `HTTP_REQUEST` from a variable; the replacement contaminated later probes until TMM was restarted. | [xc-proc-replacement-rule-init](../../tcl/bigip-bq-xc-proc-replacement-rule-init.md) · [xc-proc-replacement-in-request](../../tcl/bigip-bq-xc-proc-replacement-in-request.md) · [xc-proc-replacement-top-level](../../tcl/bigip-bq-xc-proc-replacement-top-level.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `call p` still reaches the rule's own proc when a run-time `proc ::p` exists (which answers only a direct, computed call), so `call` targets cannot be shadowed this way. `info procs ::HTTP::uri` is empty for the native and returns `::HTTP::uri` once it is a replacement proc, so an audit rule can detect a replaced provided command. | [shadow-c-call-and-info-procs](../../tcl/bigip-bq-shadow-c-call-and-info-procs.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp, iCall, cli | No persistence in scriptd: a helper proc, overrides of `iapp::is` and `tmsh::get_name`, and a global made by one iApp run are absent in the next iApp, iCall and `cli script` run (same scriptd process, fresh interpreter each run). | [shadow-sd-1-define-in-iapp](../../tcl/bigip-bq-shadow-sd-1-define-in-iapp.md) · [shadow-sd-2-check-other-iapp](../../tcl/bigip-bq-shadow-sd-2-check-other-iapp.md) · [shadow-sd-3-check-icall](../../tcl/bigip-bq-shadow-sd-3-check-icall.md) |

All evidence files for this question:

- [shadow-00-baseline](../../tcl/bigip-bq-shadow-00-baseline.md)
- [shadow-99-after-tmm-restart](../../tcl/bigip-bq-shadow-99-after-tmm-restart.md)
- [shadow-a-top-level-proc-HTTP_uri](../../tcl/bigip-bq-shadow-a-top-level-proc-HTTP_uri.md)
- [shadow-a-top-level-proc-b64encode](../../tcl/bigip-bq-shadow-a-top-level-proc-b64encode.md)
- [shadow-a-top-level-proc-log](../../tcl/bigip-bq-shadow-a-top-level-proc-log.md)
- [shadow-a-top-level-proc-lsearch](../../tcl/bigip-bq-shadow-a-top-level-proc-lsearch.md)
- [shadow-a-top-level-proc-pool](../../tcl/bigip-bq-shadow-a-top-level-proc-pool.md)
- [shadow-a-top-level-proc-string](../../tcl/bigip-bq-shadow-a-top-level-proc-string.md)
- [shadow-b1-one-tmm-request](../../tcl/bigip-bq-shadow-b1-one-tmm-request.md)
- [shadow-b2-rename-wrap-host](../../tcl/bigip-bq-shadow-b2-rename-wrap-host.md)
- [shadow-b3-delete-b64encode](../../tcl/bigip-bq-shadow-b3-delete-b64encode.md)
- [shadow-b3b-literal-after-delete](../../tcl/bigip-bq-shadow-b3b-literal-after-delete.md)
- [shadow-b4-tcl-builtin-lsearch](../../tcl/bigip-bq-shadow-b4-tcl-builtin-lsearch.md)
- [shadow-b5-namespace-eval-ip](../../tcl/bigip-bq-shadow-b5-namespace-eval-ip.md)
- [shadow-b6-after-rules-deleted](../../tcl/bigip-bq-shadow-b6-after-rules-deleted.md)
- [shadow-b7-restore-by-rename](../../tcl/bigip-bq-shadow-b7-restore-by-rename.md)
- [shadow-b7b-after-restore](../../tcl/bigip-bq-shadow-b7b-after-restore.md)
- [shadow-c-call-and-info-procs](../../tcl/bigip-bq-shadow-c-call-and-info-procs.md)
- [shadow-sd-0-check-before](../../tcl/bigip-bq-shadow-sd-0-check-before.md)
- [shadow-sd-1-define-in-iapp](../../tcl/bigip-bq-shadow-sd-1-define-in-iapp.md)
- [shadow-sd-2-check-other-iapp](../../tcl/bigip-bq-shadow-sd-2-check-other-iapp.md)
- [shadow-sd-3-check-icall](../../tcl/bigip-bq-shadow-sd-3-check-icall.md)
- [shadow-sd-4-check-cli](../../tcl/bigip-bq-shadow-sd-4-check-cli.md)
- [shadow-sd-5-check-after-restart](../../tcl/bigip-bq-shadow-sd-5-check-after-restart.md)
- [xc-proc-replacement-in-request](../../tcl/bigip-bq-xc-proc-replacement-in-request.md)
- [xc-proc-replacement-rule-init](../../tcl/bigip-bq-xc-proc-replacement-rule-init.md)
- [xc-proc-replacement-top-level](../../tcl/bigip-bq-xc-proc-replacement-top-level.md)

## What the answers mean

In TMM the command table is one per TMM interpreter, shared by every rule on the appliance and outliving rules. Any run-time `proc` or `rename` that touches a provided name (absolute, or relative inside `namespace eval`) is a configuration-wide change that may also differ per TMM. The loader validates literal calls against its static table, not the live interpreter, so it cannot catch the breakage. scriptd-hosted code cannot leak this way.

## Still open

whether `call` targets can be shadowed; whether `info commands` exposes the replacement to an audit rule (`info procs ::*::*` did not list it).
