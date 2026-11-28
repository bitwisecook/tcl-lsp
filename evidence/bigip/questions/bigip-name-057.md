# BIGIP-NAME-057: Does the rule loader reject a literal unknown command, a literal `namespace`, and a direct call of a top-level proc, while accepting the same name when it is computed?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-057
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`Family::closed_load_time_resolution` and `Family::declaration_only_top_level` (`rust/tcl-dialect/src/model/family.rs`) are true only for `F5Irules`; they turn unknown-command findings into errors for iRules.

## What is needed

Does the rule loader reject a literal unknown command, a literal `namespace`, and a direct call of a top-level proc, while accepting the same name when it is computed?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[1], [1], [1], [0]]. Lines: BNC\|BIGIP-NAME-057\|tmm0\|dyn\|1\|invalid command name "bnq57nosuch" | [check-057-tmm-a](../../tcl/bigip-bq-check-057-tmm-a.md) · [check-057-tmm-b](../../tcl/bigip-bq-check-057-tmm-b.md) · [check-057-tmm-c](../../tcl/bigip-bq-check-057-tmm-c.md) · [check-057-tmm-d](../../tcl/bigip-bq-check-057-tmm-d.md) |

All evidence files for this question:

- [check-057-tmm-a](../../tcl/bigip-bq-check-057-tmm-a.md)
- [check-057-tmm-b](../../tcl/bigip-bq-check-057-tmm-b.md)
- [check-057-tmm-c](../../tcl/bigip-bq-check-057-tmm-c.md)
- [check-057-tmm-d](../../tcl/bigip-bq-check-057-tmm-d.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-057:

````markdown
#### BIGIP-NAME-057 — Load-time resolution of literal command names

- **Question.** Does the rule loader reject a literal unknown command, a literal `namespace`, and a direct call of a top-level proc, while accepting the same name when it is computed?
- **Why the toolchain needs it.** `Family::closed_load_time_resolution` and `Family::declaration_only_top_level` (`rust/tcl-dialect/src/model/family.rs`) are true only for `F5Irules`; they turn unknown-command findings into errors for iRules.
- **Environments.** TMM rule load (four separate rules; record ACCEPT or REJECT and the loader message for each).
- **Already on record.** 21.1.0.1 build 0.0.26: (a) rejected `undefined procedure`; (b) rejected `command is disabled: "namespace"`; (c) rejected `undefined procedure: <proc>`; (d) accepted, run-time `invalid command name` (`docs/design/f5/bigip-irule-parser-measurements.md` §4a–§4c; `docs/design/analysis/name-resolution-proofs/bigip-literal-head-loader-boundary.md`).

(a) literal unknown command inside `catch`:

```tcl
when RULE_INIT { catch { bnq57nosuch } }
```

(b) literal `namespace`:

```tcl
when RULE_INIT { catch { namespace current } }
```

(c) top-level proc invoked without `call`:

```tcl
proc bnq57p {} { return 1 }
when RULE_INIT { set bnq57x [bnq57p] }
```

(d) the same unknown name, computed:

```tcl
when RULE_INIT {
    set bnq57c bnq57nosuch
    set bnc_rc [catch {eval $bnq57c} bnc_r]
    log local0. "BNC|BIGIP-NAME-057|tmm[TMM::cmp_unit]|dyn|$bnc_rc|$bnc_r"
}
```

**Expected.** Tcl 8.4 has no load phase: all four scripts are accepted and fail or succeed when run ((a) and (b) are caught, (c) returns `1`, (d) logs `1|invalid command name "bnq57nosuch"`). Expected on BIG-IP from the measurements above: REJECT, REJECT, REJECT, ACCEPT with `dyn|1|invalid command name "bnq57nosuch"`.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
