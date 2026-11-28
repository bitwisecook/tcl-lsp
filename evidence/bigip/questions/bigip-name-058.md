# BIGIP-NAME-058: Are `table` keys and subtable names opaque strings that create no Tcl variable or namespace, whatever characters they contain?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-058
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Keeps the variable-name layer out of `table` operands: the registry `table` spec (`rust/tcl-registry/src/commands/irules/table.rs`) must not give its key an `ArgRole` that the naming layer parses as `name(index)` or as a qualified name.

## What is needed

Are `table` keys and subtable names opaque strings that create no Tcl variable or namespace, whatever characters they contain?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines:  | [check-058-tmm](../../tcl/bigip-bq-check-058-tmm.md) |

All evidence files for this question:

- [check-058-tmm](../../tcl/bigip-bq-check-058-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-058:

````markdown
#### BIGIP-NAME-058 — `table` keys are not Tcl names

- **Question.** Are `table` keys and subtable names opaque strings that create no Tcl variable or namespace, whatever characters they contain?
- **Why the toolchain needs it.** Keeps the variable-name layer out of `table` operands: the registry `table` spec (`rust/tcl-registry/src/commands/irules/table.rs`) must not give its key an `ArgRole` that the naming layer parses as `name(index)` or as a qualified name.
- **Environments.** TMM `HTTP_REQUEST` (lab virtual server; `table` is not valid in `RULE_INIT`).
- **Already on record.** Not measured.

```tcl
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-058
    set bnc_obs {
        set    {table set -subtable bnq58 {a::b(c) d} V 60; table lookup -subtable bnq58 {a::b(c) d}}
        keys   {table keys -subtable bnq58}
        notvar {list [info exists {a::b(c) d}] [info exists ::bnq58] [namespace exists ::bnq58]}
        del    {table delete -subtable bnq58 -all; table keys -subtable bnq58 -count}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `set` | `0` `V` | n/a | n/a |
| `keys` | `0` `{a::b(c) d}` | n/a | n/a |
| `notvar` | `0` `0 0 0` | n/a | n/a |
| `del` | `0` `0` | n/a | n/a |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
