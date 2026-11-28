# BIGIP-NAME-037: Does an unbraced name consist of ASCII letters, digits, underscore and runs of two or more colons, with a single colon ending it?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-037
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`VarSyntax::Tcl` (`rust/tcl-dialect/src/grammar.rs`) and `is_bare_var_name` (`rust/tcl-syntax/src/naming.rs`).

## What is needed

Does an unbraced name consist of ASCII letters, digits, underscore and runs of two or more colons, with a single colon ending it?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-037-tmm](../../tcl/bigip-bq-check-037-tmm.md) · [check-037-cli](../../tcl/bigip-bq-check-037-cli.md) · [check-037-iapp](../../tcl/bigip-bq-check-037-iapp.md) · [check-037-icall](../../tcl/bigip-bq-check-037-icall.md) · [check-037-tclsh84](../../tcl/bigip-bq-check-037-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-037-tmm](../../tcl/bigip-bq-check-037-tmm.md) · [check-037-cli](../../tcl/bigip-bq-check-037-cli.md) · [check-037-iapp](../../tcl/bigip-bq-check-037-iapp.md) · [check-037-icall](../../tcl/bigip-bq-check-037-icall.md) · [check-037-tclsh84](../../tcl/bigip-bq-check-037-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-037-tmm](../../tcl/bigip-bq-check-037-tmm.md) · [check-037-cli](../../tcl/bigip-bq-check-037-cli.md) · [check-037-iapp](../../tcl/bigip-bq-check-037-iapp.md) · [check-037-icall](../../tcl/bigip-bq-check-037-icall.md) · [check-037-tclsh84](../../tcl/bigip-bq-check-037-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-037-tmm](../../tcl/bigip-bq-check-037-tmm.md) · [check-037-cli](../../tcl/bigip-bq-check-037-cli.md) · [check-037-iapp](../../tcl/bigip-bq-check-037-iapp.md) · [check-037-icall](../../tcl/bigip-bq-check-037-icall.md) · [check-037-tclsh84](../../tcl/bigip-bq-check-037-tclsh84.md) |

All evidence files for this question:

- [check-037-cli](../../tcl/bigip-bq-check-037-cli.md)
- [check-037-iapp](../../tcl/bigip-bq-check-037-iapp.md)
- [check-037-icall](../../tcl/bigip-bq-check-037-icall.md)
- [check-037-tclsh84](../../tcl/bigip-bq-check-037-tclsh84.md)
- [check-037-tmm](../../tcl/bigip-bq-check-037-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-037:

````markdown
#### BIGIP-NAME-037 — Which characters end an unbraced `$name`

- **Question.** Does an unbraced name consist of ASCII letters, digits, underscore and runs of two or more colons, with a single colon ending it?
- **Why the toolchain needs it.** `VarSyntax::Tcl` (`rust/tcl-dialect/src/grammar.rs`) and `is_bare_var_name` (`rust/tcl-syntax/src/naming.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26: complete single-byte scan. TMM consumes only `0-9A-Za-z_`; tmsh, iApp and iCall also consume bytes `aa b5 ba c0-d6 d8-f6 f8-ff` (`docs/design/analysis/name-resolution-proofs/bigip-lexical-byte-singleton-domain.md`). Colon runs inside `$name` not measured.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-037
    set bnc_obs {
        def    {set bnq37 V; set bnq37_x U; namespace eval ::bnq37n {variable v NV; variable w NW}; list}
        under  {set r "$bnq37_x,$bnq37-x,$bnq37.x"}
        colon1 {set r "$bnq37:b"}
        colon2 {set r "$bnq37n::v"}
        colon3 {set r "$bnq37n:::v"}
        trail  {set r "$bnq37n::"}
        lead   {set r "$::bnq37,${::bnq37}"}
        chain  {set r "$::bnq37n::v$::bnq37n::w"}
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
| `def` | `0`, empty | S | same |
| `under` | `0` `U,V-x,V.x` | S | same |
| `colon1` | `0` `V:b` | S | same |
| `colon2` | `0` `NV` | S | same |
| `colon3` | `0` `NV` | S | same |
| `trail` | `1` `can't read "bnq37n::": no such variable` | S | same |
| `lead` | `0` `V,V` | S | same |
| `chain` | `0` `NVNW` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
