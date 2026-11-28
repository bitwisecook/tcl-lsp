# BIGIP-NAME-044: Which formal parameter names does `proc` refuse, and with which message?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-044
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`FormalParameterError::message_for_definition_bytes` (`rust/tcl-syntax/src/formal_params.rs`) has an 8.4-only wording that includes the procedure name; `vendor_source_formal_extents` (`rust/tcl-syntax/src/naming/vendor_source.rs`) reads F5 formal lists with the Tcl grammar.

## What is needed

Which formal parameter names does `proc` refuse, and with which message?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-044-tmm](../../tcl/bigip-bq-check-044-tmm.md) · [check-044-cli](../../tcl/bigip-bq-check-044-cli.md) · [check-044-iapp](../../tcl/bigip-bq-check-044-iapp.md) · [check-044-icall](../../tcl/bigip-bq-check-044-icall.md) · [check-044-tclsh84](../../tcl/bigip-bq-check-044-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-044-tmm](../../tcl/bigip-bq-check-044-tmm.md) · [check-044-cli](../../tcl/bigip-bq-check-044-cli.md) · [check-044-iapp](../../tcl/bigip-bq-check-044-iapp.md) · [check-044-icall](../../tcl/bigip-bq-check-044-icall.md) · [check-044-tclsh84](../../tcl/bigip-bq-check-044-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-044-tmm](../../tcl/bigip-bq-check-044-tmm.md) · [check-044-cli](../../tcl/bigip-bq-check-044-cli.md) · [check-044-iapp](../../tcl/bigip-bq-check-044-iapp.md) · [check-044-icall](../../tcl/bigip-bq-check-044-icall.md) · [check-044-tclsh84](../../tcl/bigip-bq-check-044-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-044-tmm](../../tcl/bigip-bq-check-044-tmm.md) · [check-044-cli](../../tcl/bigip-bq-check-044-cli.md) · [check-044-iapp](../../tcl/bigip-bq-check-044-iapp.md) · [check-044-icall](../../tcl/bigip-bq-check-044-icall.md) · [check-044-tclsh84](../../tcl/bigip-bq-check-044-tclsh84.md) |

All evidence files for this question:

- [check-044-cli](../../tcl/bigip-bq-check-044-cli.md)
- [check-044-iapp](../../tcl/bigip-bq-check-044-iapp.md)
- [check-044-icall](../../tcl/bigip-bq-check-044-icall.md)
- [check-044-tclsh84](../../tcl/bigip-bq-check-044-tclsh84.md)
- [check-044-tmm](../../tcl/bigip-bq-check-044-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-044:

````markdown
#### BIGIP-NAME-044 — Formal parameter names that are qualified or look like array elements

- **Question.** Which formal parameter names does `proc` refuse, and with which message?
- **Why the toolchain needs it.** `FormalParameterError::message_for_definition_bytes` (`rust/tcl-syntax/src/formal_params.rs`) has an 8.4-only wording that includes the procedure name; `vendor_source_formal_extents` (`rust/tcl-syntax/src/naming/vendor_source.rs`) reads F5 formal lists with the Tcl grammar.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Not measured on BIG-IP.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-044
    set bnc_obs {
        qualf  {proc ::bnq44a {x::y} {}}
        arrf   {proc ::bnq44b {x(y)} {}}
        emptyf {proc ::bnq44c {{}} {}}
        colonf {proc ::bnq44d {x:y} {return ${x:y}}; ::bnq44d V}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `qualf` | `1` `procedure "bnq44a" has formal parameter "x::y" that is not a simple name` | N (8.4 wording; whether the name is reported with or without qualifiers is to be confirmed with tclsh8.4) | `formal parameter "x::y" is not a simple name` |
| `arrf` | `1` `procedure "bnq44b" has formal parameter "x(y)" that is an array element` | N (same caveat) | `formal parameter "x(y)" is an array element` |
| `emptyf` | `1` `procedure "bnq44c" has argument with no name` | N (same caveat) | `argument with no name` |
| `colonf` | `0` `V` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |

### 4.7 iRules in TMM

These checks have no tclsh form. Where a "Tcl 8.4" column is given it states what ordinary 8.4 naming rules would produce if the F5 object were an ordinary Tcl namespace, command or variable; a `differs` verdict there is information, not a fault. Checks that need traffic say so.
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
