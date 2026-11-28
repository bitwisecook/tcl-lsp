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

F5-N01: APL capability probes (none) and TMM literal-control acceptance. F5-N11: cross-rule visibility and rename of rule procs. F5-N13: proc and event contexts, cross-rule `static::`. Stock controls missing for `display-name-roundtrip`, `duplicate-display-slots`, `lone-colon-command`, `oo-forward-owned-target`, and 8.4 for `namespace-path-relative`, `namespace-unknown-handler`. The REQUEST's named variant splits (such as `F5-N07-import-rename-RULE_INIT`).
