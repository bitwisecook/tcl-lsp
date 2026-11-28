# BIGIP-NAME-019: How do the two string operations treat colon runs, trailing colons and single colons?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-019
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::namespace_qualifier_bytes`, `namespace_tail_bytes` and `namespace_text_result` (`rust/tcl-syntax/src/naming/native.rs`); the last has an 8.4-specific result form.

## What is needed

How do the two string operations treat colon runs, trailing colons and single colons?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-019-tmm](../../tcl/bigip-bq-check-019-tmm.md) · [check-019-cli](../../tcl/bigip-bq-check-019-cli.md) · [check-019-iapp](../../tcl/bigip-bq-check-019-iapp.md) · [check-019-icall](../../tcl/bigip-bq-check-019-icall.md) · [check-019-tclsh84](../../tcl/bigip-bq-check-019-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-019-tmm](../../tcl/bigip-bq-check-019-tmm.md) · [check-019-cli](../../tcl/bigip-bq-check-019-cli.md) · [check-019-iapp](../../tcl/bigip-bq-check-019-iapp.md) · [check-019-icall](../../tcl/bigip-bq-check-019-icall.md) · [check-019-tclsh84](../../tcl/bigip-bq-check-019-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-019-tmm](../../tcl/bigip-bq-check-019-tmm.md) · [check-019-cli](../../tcl/bigip-bq-check-019-cli.md) · [check-019-iapp](../../tcl/bigip-bq-check-019-iapp.md) · [check-019-icall](../../tcl/bigip-bq-check-019-icall.md) · [check-019-tclsh84](../../tcl/bigip-bq-check-019-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-019-tmm](../../tcl/bigip-bq-check-019-tmm.md) · [check-019-cli](../../tcl/bigip-bq-check-019-cli.md) · [check-019-iapp](../../tcl/bigip-bq-check-019-iapp.md) · [check-019-icall](../../tcl/bigip-bq-check-019-icall.md) · [check-019-tclsh84](../../tcl/bigip-bq-check-019-tclsh84.md) |

All evidence files for this question:

- [check-019-cli](../../tcl/bigip-bq-check-019-cli.md)
- [check-019-iapp](../../tcl/bigip-bq-check-019-iapp.md)
- [check-019-icall](../../tcl/bigip-bq-check-019-icall.md)
- [check-019-tclsh84](../../tcl/bigip-bq-check-019-tclsh84.md)
- [check-019-tmm](../../tcl/bigip-bq-check-019-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-019:

````markdown
#### BIGIP-NAME-019 — `namespace qualifiers` and `namespace tail` on odd spellings

- **Question.** How do the two string operations treat colon runs, trailing colons and single colons?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::namespace_qualifier_bytes`, `namespace_tail_bytes` and `namespace_text_result` (`rust/tcl-syntax/src/naming/native.rs`); the last has an 8.4-specific result form.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Not measured on BIG-IP.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-019
    set bnc_obs {
        quals {list [namespace qualifiers ::a::b::c] [namespace qualifiers a:::b] [namespace qualifiers :::::] [namespace qualifiers foo:::] [namespace qualifiers a:b] [namespace qualifiers ::a]}
        tails {list [namespace tail ::a::b::c] [namespace tail a:::b] [namespace tail :::::] [namespace tail foo:::] [namespace tail a:b] [namespace tail ::]}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `quals` | `0` `::a::b a {} foo {} {}` | V-ns for `:::::` and `foo:::`; S for the rest | same |
| `tails` | `0` `c b {} {} a:b {}` | V-ns for `:::::`, `foo:::`, `::`; S for the rest | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
