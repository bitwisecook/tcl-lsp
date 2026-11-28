# BIGIP-NAME-014: Is there an `unknown` command and auto-loader in the interpreter, is `namespace unknown` absent, and does an `unknown` proc in a child interpreter receive unresolved names?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-014
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The 8.4 column of the `namespace unknown` rows in `namespace_op_vectors.txt` is a `bad option` error; `autoload_command_candidates` (`rust/tcl-syntax/src/naming/autoload.rs`) assumes an auto-loader exists only where `unknown` does.

## What is needed

Is there an `unknown` command and auto-loader in the interpreter, is `namespace unknown` absent, and does an `unknown` proc in a child interpreter receive unresolved names?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `auto` (F5 `0\|0 0`, control `0\|1 1`), `exists` (F5 `0\|`, control `0\|unknown`) | [check-014-tmm](../../tcl/bigip-bq-check-014-tmm.md) · [check-014-cli](../../tcl/bigip-bq-check-014-cli.md) · [check-014-iapp](../../tcl/bigip-bq-check-014-iapp.md) · [check-014-icall](../../tcl/bigip-bq-check-014-icall.md) · [check-014-tclsh84](../../tcl/bigip-bq-check-014-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-014-tmm](../../tcl/bigip-bq-check-014-tmm.md) · [check-014-cli](../../tcl/bigip-bq-check-014-cli.md) · [check-014-iapp](../../tcl/bigip-bq-check-014-iapp.md) · [check-014-icall](../../tcl/bigip-bq-check-014-icall.md) · [check-014-tclsh84](../../tcl/bigip-bq-check-014-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-014-tmm](../../tcl/bigip-bq-check-014-tmm.md) · [check-014-cli](../../tcl/bigip-bq-check-014-cli.md) · [check-014-iapp](../../tcl/bigip-bq-check-014-iapp.md) · [check-014-icall](../../tcl/bigip-bq-check-014-icall.md) · [check-014-tclsh84](../../tcl/bigip-bq-check-014-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-014-tmm](../../tcl/bigip-bq-check-014-tmm.md) · [check-014-cli](../../tcl/bigip-bq-check-014-cli.md) · [check-014-iapp](../../tcl/bigip-bq-check-014-iapp.md) · [check-014-icall](../../tcl/bigip-bq-check-014-icall.md) · [check-014-tclsh84](../../tcl/bigip-bq-check-014-tclsh84.md) |

All evidence files for this question:

- [check-014-cli](../../tcl/bigip-bq-check-014-cli.md)
- [check-014-iapp](../../tcl/bigip-bq-check-014-iapp.md)
- [check-014-icall](../../tcl/bigip-bq-check-014-icall.md)
- [check-014-tclsh84](../../tcl/bigip-bq-check-014-tclsh84.md)
- [check-014-tmm](../../tcl/bigip-bq-check-014-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-014:

````markdown
#### BIGIP-NAME-014 — `unknown` and `namespace unknown`

- **Question.** Is there an `unknown` command and auto-loader in the interpreter, is `namespace unknown` absent, and does an `unknown` proc in a child interpreter receive unresolved names?
- **Why the toolchain needs it.** The 8.4 column of the `namespace unknown` rows in `namespace_op_vectors.txt` is a `bad option` error; `autoload_command_candidates` (`rust/tcl-syntax/src/naming/autoload.rs`) assumes an auto-loader exists only where `unknown` does.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1: `unknown`, `auto_load` and friends are absent from TMM (`docs/design/f5/bigip-irule-parser-measurements.md` §4b); a child-interpreter `unknown` handler works in all seven contexts (`unknown-isolated-child`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-014
    set bnc_obs {
        exists {info commands unknown}
        nsunk  {namespace unknown}
        child  {set i [interp create]; interp eval $i {proc unknown {args} {return [list UNK $args]}}; set r [interp eval $i {bnq14nosuch a b}]; interp delete $i; set r}
        auto   {list [info exists ::auto_path] [llength [info commands auto_load]]}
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
| `exists` | `0` `unknown` | S (stock tclsh with `init.tcl`) | same |
| `nsunk` | `1` `bad option "unknown": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which` | V-ns | `0 ::unknown` |
| `child` | `0` `UNK {bnq14nosuch a b}` | S | same |
| `auto` | `0` `1 1` | S (stock tclsh) | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: auto, exists. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. TMM has no `unknown` proc and no `auto_*` machinery; an unknown command is an error with no fallback.

## Still open

Nothing for 21.x.
