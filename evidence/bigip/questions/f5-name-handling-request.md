# The F5-N01 to F5-N16 name-handling backlog: which context and variant cells are still missing?

- **Status:** partly answered
- **Asked by:** `experiments/name-handling/f5/REQUEST.md`
- **Waiting on it:** the name-handling implementation on `work` (see `experiments/name-handling/README.md`)
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Most cells were measured on 2026-10-12 (runs `nh20261012*`); this file maps what is still missing.

## What is needed

Only missing variants: see Still open.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-10-12 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT/proc/event, cli, iApp, iCall, APL, stock | F5-N02–N10, N12, N14–N16: every NH case in all contexts (runs `broad1`, `broad2`, `aplbroad1`, stock `naming-bigip-pattern-*`). F5-N01: runs `cap2`, `cap3`, `literal1` (tmsh contexts only), `harness1/2`, `repair2`. F5-N13: `persist1` (RULE_INIT only). | `evidence/tcl/bigip-log-nh20261012broad1-*`, `bigip-apl-*`, `bigip-log-nh20261012cap2-*` |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | F5-N11: rule procs live outside Tcl namespaces and are reached only by `call` (see rule proc home). F5-N13: per-TMM state and re-save (TS-01); global commands persist across rules (shadowing). | [rule-proc-home](rule-proc-home.md) · [ts01-per-tmm-state](ts01-per-tmm-state.md) · [tmm-command-shadowing](tmm-command-shadowing.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | F5-N11 across rules: a literal bare `call p` naming another rule's proc fails at attach (`::p(rule::procedure) cannot be found`); `call bnc_ra::p` and `call /Common/bnc_ra::p` work, `Common/bnc_ra::p` and `::bnc_ra::p` do not; `rename` cannot reach a rule proc; with the same tail in two rules a bare `call` takes the caller's own; replacing the provider rule takes effect for the next request, and emptying or deleting a referenced provider is refused. Two rules that reference each other cannot be deleted at all. | [n11-call-literal-bare-other-rule](../../tcl/bigip-bq-n11-call-literal-bare-other-rule.md) · [n11-call-computed-targets](../../tcl/bigip-bq-n11-call-computed-targets.md) · [n11-call-same-tail-two-rules](../../tcl/bigip-bq-n11-call-same-tail-two-rules.md) · [n11-call-provider-lifetime](../../tcl/bigip-bq-n11-call-provider-lifetime.md) · [rule-reference-cycle-21.1](../rule-reference-cycle-21.1.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | F5-N13: `static::` written in one rule's `RULE_INIT` is read by another rule's event and by its proc; a `static::` counter persists across connections per TMM; locals do not. | [n13-static-across-rules](../../tcl/bigip-bq-n13-static-across-rules.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | on-box tclsh 8.4.13 / 8.5.13 | The missing stock controls were run with the same bytes: `display-name-roundtrip`, `duplicate-display-slots`, `lone-colon-command`, `oo-forward-owned-target` on 8.4 and 8.5, and `namespace-path-relative`, `namespace-unknown-handler` on 8.4. | [stock-display-name-roundtrip-tclsh84](../../tcl/bigip-bq-stock-display-name-roundtrip-tclsh84.md) · [stock-duplicate-display-slots-tclsh84](../../tcl/bigip-bq-stock-duplicate-display-slots-tclsh84.md) · [stock-lone-colon-command-tclsh84](../../tcl/bigip-bq-stock-lone-colon-command-tclsh84.md) · [stock-oo-forward-owned-target-tclsh84](../../tcl/bigip-bq-stock-oo-forward-owned-target-tclsh84.md) · [stock-namespace-path-relative-tclsh84](../../tcl/bigip-bq-stock-namespace-path-relative-tclsh84.md) · [stock-namespace-unknown-handler-tclsh84](../../tcl/bigip-bq-stock-namespace-unknown-handler-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp APL callback (browser) | F5-N01 in APL: the 17 capability probes of `nh20261012aplcap1` rendered: 8.4.6 in `::script`; `namespace eval/code/export/import`, `interp create/alias`, execution traces and dynamic `proc` work; `namespace path/ensemble/upvar` are bad options; `tcltest` fails (`can't read "debug"`); `oo::class` and `call` do not exist; `catch` takes no options variable. | [aplcap-version](../../tcl/bigip-bq-aplcap-version.md) · [aplcap-namespace-path](../../tcl/bigip-bq-aplcap-namespace-path.md) · [aplcap-interp-create](../../tcl/bigip-bq-aplcap-interp-create.md) · [aplcap-proc-dynamic](../../tcl/bigip-bq-aplcap-proc-dynamic.md) · [aplcap-call](../../tcl/bigip-bq-aplcap-call.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader + TMM | F5-N01 TMM literal control: verdict for every stock command named literally, with run-time presence; 15 names refused at load exist at run time (reachable through a computed head), and `encoding` and `history` pass the loader but do not exist. | [irule-literal-stock-commands-21.1](../irule-literal-stock-commands-21.1.md) · [n01-runtime-command-presence](../../tcl/bigip-bq-n01-runtime-command-presence.md) |

All evidence files for this question:

- [aplcap-call](../../tcl/bigip-bq-aplcap-call.md)
- [aplcap-catch-options](../../tcl/bigip-bq-aplcap-catch-options.md)
- [aplcap-encoding](../../tcl/bigip-bq-aplcap-encoding.md)
- [aplcap-interp-alias](../../tcl/bigip-bq-aplcap-interp-alias.md)
- [aplcap-interp-create](../../tcl/bigip-bq-aplcap-interp-create.md)
- [aplcap-namespace-code](../../tcl/bigip-bq-aplcap-namespace-code.md)
- [aplcap-namespace-ensemble](../../tcl/bigip-bq-aplcap-namespace-ensemble.md)
- [aplcap-namespace-eval](../../tcl/bigip-bq-aplcap-namespace-eval.md)
- [aplcap-namespace-export](../../tcl/bigip-bq-aplcap-namespace-export.md)
- [aplcap-namespace-import](../../tcl/bigip-bq-aplcap-namespace-import.md)
- [aplcap-namespace-path](../../tcl/bigip-bq-aplcap-namespace-path.md)
- [aplcap-namespace-upvar](../../tcl/bigip-bq-aplcap-namespace-upvar.md)
- [aplcap-proc-dynamic](../../tcl/bigip-bq-aplcap-proc-dynamic.md)
- [aplcap-tcloo](../../tcl/bigip-bq-aplcap-tcloo.md)
- [aplcap-tcltest](../../tcl/bigip-bq-aplcap-tcltest.md)
- [aplcap-trace-execution](../../tcl/bigip-bq-aplcap-trace-execution.md)
- [aplcap-version](../../tcl/bigip-bq-aplcap-version.md)
- [n01-runtime-command-presence](../../tcl/bigip-bq-n01-runtime-command-presence.md)
- [n11-call-computed-targets](../../tcl/bigip-bq-n11-call-computed-targets.md)
- [n11-call-literal-bare-other-rule](../../tcl/bigip-bq-n11-call-literal-bare-other-rule.md)
- [n11-call-provider-lifetime](../../tcl/bigip-bq-n11-call-provider-lifetime.md)
- [n11-call-same-tail-two-rules](../../tcl/bigip-bq-n11-call-same-tail-two-rules.md)
- [n13-static-across-rules](../../tcl/bigip-bq-n13-static-across-rules.md)
- [stock-display-name-roundtrip-tclsh84](../../tcl/bigip-bq-stock-display-name-roundtrip-tclsh84.md)
- [stock-display-name-roundtrip-tclsh85](../../tcl/bigip-bq-stock-display-name-roundtrip-tclsh85.md)
- [stock-duplicate-display-slots-tclsh84](../../tcl/bigip-bq-stock-duplicate-display-slots-tclsh84.md)
- [stock-duplicate-display-slots-tclsh85](../../tcl/bigip-bq-stock-duplicate-display-slots-tclsh85.md)
- [stock-lone-colon-command-tclsh84](../../tcl/bigip-bq-stock-lone-colon-command-tclsh84.md)
- [stock-lone-colon-command-tclsh85](../../tcl/bigip-bq-stock-lone-colon-command-tclsh85.md)
- [stock-namespace-path-relative-tclsh84](../../tcl/bigip-bq-stock-namespace-path-relative-tclsh84.md)
- [stock-namespace-unknown-handler-tclsh84](../../tcl/bigip-bq-stock-namespace-unknown-handler-tclsh84.md)
- [stock-oo-forward-owned-target-tclsh84](../../tcl/bigip-bq-stock-oo-forward-owned-target-tclsh84.md)
- [stock-oo-forward-owned-target-tclsh85](../../tcl/bigip-bq-stock-oo-forward-owned-target-tclsh85.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/REQUEST.md`:

```markdown
# BIG-IP name-handling request

Moved on 2026-11-28 to [`evidence/bigip/questions/f5-name-handling-request.md`](../../../evidence/bigip/questions/f5-name-handling-request.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../evidence/bigip/README.md)).
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

The REQUEST's named variant splits (such as `F5-N07-import-rename-RULE_INIT`).
