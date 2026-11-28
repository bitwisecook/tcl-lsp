# BIGIP-NAME-013: After an alias command is renamed, does `interp alias {} <old name>` still describe it, and does the renamed command keep its fixed arguments?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-013
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`NativeNameProjection::alias_registration_replacement_key` and `alias_registration_key` (`rust/tcl-syntax/src/naming/native.rs`) keep 8.4's alias-record coordinate separate from the command's current slot.

## What is needed

After an alias command is renamed, does `interp alias {} <old name>` still describe it, and does the renamed command keep its fixed arguments?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-013-tmm](../../tcl/bigip-bq-check-013-tmm.md) · [check-013-cli](../../tcl/bigip-bq-check-013-cli.md) · [check-013-iapp](../../tcl/bigip-bq-check-013-iapp.md) · [check-013-icall](../../tcl/bigip-bq-check-013-icall.md) · [check-013-tclsh84](../../tcl/bigip-bq-check-013-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-013-tmm](../../tcl/bigip-bq-check-013-tmm.md) · [check-013-cli](../../tcl/bigip-bq-check-013-cli.md) · [check-013-iapp](../../tcl/bigip-bq-check-013-iapp.md) · [check-013-icall](../../tcl/bigip-bq-check-013-icall.md) · [check-013-tclsh84](../../tcl/bigip-bq-check-013-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-013-tmm](../../tcl/bigip-bq-check-013-tmm.md) · [check-013-cli](../../tcl/bigip-bq-check-013-cli.md) · [check-013-iapp](../../tcl/bigip-bq-check-013-iapp.md) · [check-013-icall](../../tcl/bigip-bq-check-013-icall.md) · [check-013-tclsh84](../../tcl/bigip-bq-check-013-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-013-tmm](../../tcl/bigip-bq-check-013-tmm.md) · [check-013-cli](../../tcl/bigip-bq-check-013-cli.md) · [check-013-iapp](../../tcl/bigip-bq-check-013-iapp.md) · [check-013-icall](../../tcl/bigip-bq-check-013-icall.md) · [check-013-tclsh84](../../tcl/bigip-bq-check-013-tclsh84.md) |

All evidence files for this question:

- [check-013-cli](../../tcl/bigip-bq-check-013-cli.md)
- [check-013-iapp](../../tcl/bigip-bq-check-013-iapp.md)
- [check-013-icall](../../tcl/bigip-bq-check-013-icall.md)
- [check-013-tclsh84](../../tcl/bigip-bq-check-013-tclsh84.md)
- [check-013-tmm](../../tcl/bigip-bq-check-013-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-013:

````markdown
#### BIGIP-NAME-013 — Alias record after `rename`

- **Question.** After an alias command is renamed, does `interp alias {} <old name>` still describe it, and does the renamed command keep its fixed arguments?
- **Why the toolchain needs it.** `NativeNameProjection::alias_registration_replacement_key` and `alias_registration_key` (`rust/tcl-syntax/src/naming/native.rs`) keep 8.4's alias-record coordinate separate from the command's current slot.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM (RULE_INIT, proc, HTTP_REQUEST) agrees with on-box tclsh 8.4.13 (`alias-prefix-lifetime`, `evidence/tcl/bigip-log-nh20261012exact2-tmm-RULE_INIT-*.md`). tmsh-hosted contexts failed earlier for the proc-placement reason in BIGIP-NAME-041.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-013
    set bnc_obs {
        def  {namespace eval ::bnq13 {}; proc ::bnq13::t {a b} {list $a $b}; interp alias {} ::bnq13::a {} ::bnq13::t {a b}; rename ::bnq13::a ::bnq13::r; list}
        old  {interp alias {} ::bnq13::a}
        call {::bnq13::r {c d}}
        new  {list [catch {interp alias {} ::bnq13::r} m] $m}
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
| `old` | `0` `::bnq13::t {a b}` | T84 (`alias-prefix-lifetime`) | same on tclsh 8.5.13 |
| `call` | `0` `{a b} {c d}` | T84 | same |
| `new` | `0`, to be recorded | to be confirmed with tclsh8.4 | to be recorded |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
