# BIGIP-NAME-007: Is a lone `:` an ordinary character in a command name, and is a `proc` whose name starts with `:` refused inside a non-global namespace?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-007
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The lone-colon rows of `command_resolution_vectors.txt` carry `8.4-8.5=!ERROR` for a leading-colon proc in a non-global namespace; F5 is assumed to take the 8.4 column. Publication goes through `NativeNameProtocol::command_publication_input` (`rust/tcl-syntax/src/naming/native.rs`).

## What is needed

Is a lone `:` an ordinary character in a command name, and is a `proc` whose name starts with `:` refused inside a non-global namespace?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-007-tmm](../../tcl/bigip-bq-check-007-tmm.md) · [check-007-cli](../../tcl/bigip-bq-check-007-cli.md) · [check-007-iapp](../../tcl/bigip-bq-check-007-iapp.md) · [check-007-icall](../../tcl/bigip-bq-check-007-icall.md) · [check-007-tclsh84](../../tcl/bigip-bq-check-007-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Differs from the tclsh 8.4.13 control in `lead` (F5 `0\|0 {}`, control `0\|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}`) | [check-007-tmm](../../tcl/bigip-bq-check-007-tmm.md) · [check-007-cli](../../tcl/bigip-bq-check-007-cli.md) · [check-007-iapp](../../tcl/bigip-bq-check-007-iapp.md) · [check-007-icall](../../tcl/bigip-bq-check-007-icall.md) · [check-007-tclsh84](../../tcl/bigip-bq-check-007-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Differs from the tclsh 8.4.13 control in `lead` (F5 `0\|0 {}`, control `0\|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}`) | [check-007-tmm](../../tcl/bigip-bq-check-007-tmm.md) · [check-007-cli](../../tcl/bigip-bq-check-007-cli.md) · [check-007-iapp](../../tcl/bigip-bq-check-007-iapp.md) · [check-007-icall](../../tcl/bigip-bq-check-007-icall.md) · [check-007-tclsh84](../../tcl/bigip-bq-check-007-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Differs from the tclsh 8.4.13 control in `lead` (F5 `0\|0 {}`, control `0\|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}`) | [check-007-tmm](../../tcl/bigip-bq-check-007-tmm.md) · [check-007-cli](../../tcl/bigip-bq-check-007-cli.md) · [check-007-iapp](../../tcl/bigip-bq-check-007-iapp.md) · [check-007-icall](../../tcl/bigip-bq-check-007-icall.md) · [check-007-tclsh84](../../tcl/bigip-bq-check-007-tclsh84.md) |

All evidence files for this question:

- [check-007-cli](../../tcl/bigip-bq-check-007-cli.md)
- [check-007-iapp](../../tcl/bigip-bq-check-007-iapp.md)
- [check-007-icall](../../tcl/bigip-bq-check-007-icall.md)
- [check-007-tclsh84](../../tcl/bigip-bq-check-007-tclsh84.md)
- [check-007-tmm](../../tcl/bigip-bq-check-007-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-007:

````markdown
#### BIGIP-NAME-007 — Single colons are ordinary name characters; leading `:` in a namespace

- **Question.** Is a lone `:` an ordinary character in a command name, and is a `proc` whose name starts with `:` refused inside a non-global namespace?
- **Why the toolchain needs it.** The lone-colon rows of `command_resolution_vectors.txt` carry `8.4-8.5=!ERROR` for a leading-colon proc in a non-global namespace; F5 is assumed to take the 8.4 column. Publication goes through `NativeNameProtocol::command_publication_input` (`rust/tcl-syntax/src/naming/native.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 tmsh-hosted contexts only: a proc named `:` defined inside `namespace eval` was callable (`lone-colon-command`), consistent with those contexts creating it in `::`. No TMM result on record.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-007
    set bnc_obs {
        def   {namespace eval ::bnq7 {}; proc ::bnq7::a:b {} {return MID}; proc ::bnq7::c: {} {return END}; proc ::bnq7:g {} {return GLOBALCOLON}; list}
        mid   {::bnq7::a:b}
        end   {::bnq7::c:}
        glob  {bnq7:g}
        which {namespace eval ::bnq7 {namespace which -command c:}}
        lead  {set c [catch {namespace eval ::bnq7 {proc :bnq7l {} {return LEAD}}} m]; catch {rename :bnq7l {}}; list $c $m}
        leadg {proc :bnq7g {} {return LEADG}; set r [:bnq7g]; rename :bnq7g {}; set r}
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
| `mid` | `0` `MID` | V-cmd | same |
| `end` | `0` `END` | V-ns (proc-1.6 rows) | same |
| `glob` | `0` `GLOBALCOLON` | V-cmd (`a:b`) | same |
| `which` | `0` `::bnq7::c:` | V-ns | same |
| `lead` | `0` `1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}` | V-cmd header (8.4 and 8.5 refuse) | 8.6+: `0 {}` |
| `leadg` | `0` `LEADG` | V-cmd | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: cli script: lead; iApp: lead; iCall: lead. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. Explained: scriptd's `proc` is a wrapper that creates every relative name in `::`, where a leading `:` is allowed ([f5-tcl-quirk-origins](f5-tcl-quirk-origins.md)).

## Still open

Nothing for 21.x.
