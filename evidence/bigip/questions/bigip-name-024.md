# BIGIP-NAME-024: Do imports create commands in the importing namespace, is re-import of the same command a no-op, and are conflicts refused without `-force`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-024
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::namespace_pattern_input`, `namespace_import_forces` and `namespace_export_clears` (`rust/tcl-syntax/src/naming/native.rs`).

## What is needed

Do imports create commands in the importing namespace, is re-import of the same command a no-op, and are conflicts refused without `-force`?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `again` (F5 `1\|can't import command "p": already exists`, control `0\|`) | [check-024-tmm](../../tcl/bigip-bq-check-024-tmm.md) · [check-024-cli](../../tcl/bigip-bq-check-024-cli.md) · [check-024-iapp](../../tcl/bigip-bq-check-024-iapp.md) · [check-024-icall](../../tcl/bigip-bq-check-024-icall.md) · [check-024-tclsh84](../../tcl/bigip-bq-check-024-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Differs from the tclsh 8.4.13 control in `again` (F5 `1\|can't import command "p": already exists`, control `0\|`) | [check-024-tmm](../../tcl/bigip-bq-check-024-tmm.md) · [check-024-cli](../../tcl/bigip-bq-check-024-cli.md) · [check-024-iapp](../../tcl/bigip-bq-check-024-iapp.md) · [check-024-icall](../../tcl/bigip-bq-check-024-icall.md) · [check-024-tclsh84](../../tcl/bigip-bq-check-024-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Differs from the tclsh 8.4.13 control in `again` (F5 `1\|can't import command "p": already exists`, control `0\|`) | [check-024-tmm](../../tcl/bigip-bq-check-024-tmm.md) · [check-024-cli](../../tcl/bigip-bq-check-024-cli.md) · [check-024-iapp](../../tcl/bigip-bq-check-024-iapp.md) · [check-024-icall](../../tcl/bigip-bq-check-024-icall.md) · [check-024-tclsh84](../../tcl/bigip-bq-check-024-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Differs from the tclsh 8.4.13 control in `again` (F5 `1\|can't import command "p": already exists`, control `0\|`) | [check-024-tmm](../../tcl/bigip-bq-check-024-tmm.md) · [check-024-cli](../../tcl/bigip-bq-check-024-cli.md) · [check-024-iapp](../../tcl/bigip-bq-check-024-iapp.md) · [check-024-icall](../../tcl/bigip-bq-check-024-icall.md) · [check-024-tclsh84](../../tcl/bigip-bq-check-024-tclsh84.md) |

All evidence files for this question:

- [check-024-cli](../../tcl/bigip-bq-check-024-cli.md)
- [check-024-iapp](../../tcl/bigip-bq-check-024-iapp.md)
- [check-024-icall](../../tcl/bigip-bq-check-024-icall.md)
- [check-024-tclsh84](../../tcl/bigip-bq-check-024-tclsh84.md)
- [check-024-tmm](../../tcl/bigip-bq-check-024-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-024:

````markdown
#### BIGIP-NAME-024 — `namespace import`, `export`, `forget`

- **Question.** Do imports create commands in the importing namespace, is re-import of the same command a no-op, and are conflicts refused without `-force`?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::namespace_pattern_input`, `namespace_import_forces` and `namespace_export_clears` (`rust/tcl-syntax/src/naming/native.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: import, `-force`, conflict message and origin all as 8.4 (`import-*` cases, `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-8.md`, `…-9.md`, `…-18.md`). On build 0.0.26 a second run of an import script in TMM answered `can't import command "p": already exists` (`evidence/tcl/bigip-r2286c-dynamic-namespace-import.md`); 8.4.20 treats re-import of the same origin as a no-op, so the `again` row may show 8.4.6 behaviour rather than an F5 change.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-024
    set bnc_obs {
        def    {namespace eval ::bnq24a {namespace export p}; proc ::bnq24a::p {} {return A}; proc ::bnq24a::q {} {return Q}; namespace eval ::bnq24b {}; list}
        imp    {namespace eval ::bnq24b {namespace import ::bnq24a::*}; lsort [info commands ::bnq24b::*]}
        call   {::bnq24b::p}
        again  {namespace eval ::bnq24b {namespace import ::bnq24a::p}}
        clash  {proc ::bnq24b::q {} {return LOCAL}; namespace eval ::bnq24a {namespace export q}; namespace eval ::bnq24b {namespace import ::bnq24a::q}}
        force  {namespace eval ::bnq24b {namespace import -force ::bnq24a::q}; ::bnq24b::q}
        forget {namespace eval ::bnq24b {namespace forget ::bnq24a::p}; namespace which -command ::bnq24b::p}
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
| `imp` | `0` `::bnq24b::p` | V-ns | same |
| `call` | `0` `A` | V-ns | same |
| `again` | `0`, empty | V-ns (pinned on 8.4.20; confirm on 8.4.6) | same |
| `clash` | `1` `can't import command "q": already exists` | V-ns | same |
| `force` | `0` `Q` | V-ns | same |
| `forget` | `0`, empty | V-ns | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |

### 4.4 Variables and array elements
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: again; cli script: again; iApp: again; iCall: again. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. Explained: re-importing an already imported command fails in stock 8.4.6; 8.4.11 relaxed it ([f5-tcl-quirk-origins](f5-tcl-quirk-origins.md)).

## Still open

Nothing for 21.x.
