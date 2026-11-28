# BIGIP-NAME-001: Which Tcl does this environment report, in which namespace and at which call level does the script body run, and what is the `namespace` subcommand table?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-001
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Every other result is filed against this identity. `Family::F5_FORK_POINT` (`rust/tcl-dialect/src/model/family.rs`) pins the fork at 8.4.6; `BigIpExecutionContext` (`rust/tcl-dialect/src/model/bigip_execution_context.rs`) records 152 commands for TMM and 95 for the tmsh-hosted contexts.

## What is needed

Which Tcl does this environment report, in which namespace and at which call level does the script body run, and what is the `namespace` subcommand table?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `count` (F5 `0\|152 0 131`, control `0\|85 7 1`), `plat` (F5 `0\|byteOrder machine os osVersion platform tmmVersion wordSize`, control `0\|byteOrder machine os osVersion platform threaded user wordSize`), `tmm` (F5 `0\|0 4`, control `0\|1 {invalid command name "TMM::cmp_count"}`), `ver` (F5 `0\|8.4.6 8.4 1 8.4`, control `0\|8.4.13 8.4 1 8.4`) | [check-001-tmm](../../tcl/bigip-bq-check-001-tmm.md) · [check-001-cli](../../tcl/bigip-bq-check-001-cli.md) · [check-001-iapp](../../tcl/bigip-bq-check-001-iapp.md) · [check-001-icall](../../tcl/bigip-bq-check-001-icall.md) · [check-001-tclsh84](../../tcl/bigip-bq-check-001-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Differs from the tclsh 8.4.13 control in `count` (F5 `0\|95 1 5`, control `0\|85 7 1`), `frame` (F5 `0\|::script 1`, control `0\|:: 0`), `plat` (F5 `0\|byteOrder machine os osVersion platform user wordSize`, control `0\|byteOrder machine os osVersion platform threaded user wordSize`), `tmsh` (F5 `0\|0 21.1.0.1`, control `0\|1 {invalid command name "tmsh::version"}`), `ver` (F5 `0\|8.4.6 8.4 1 8.4`, control `0\|8.4.13 8.4 1 8.4`) | [check-001-tmm](../../tcl/bigip-bq-check-001-tmm.md) · [check-001-cli](../../tcl/bigip-bq-check-001-cli.md) · [check-001-iapp](../../tcl/bigip-bq-check-001-iapp.md) · [check-001-icall](../../tcl/bigip-bq-check-001-icall.md) · [check-001-tclsh84](../../tcl/bigip-bq-check-001-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Differs from the tclsh 8.4.13 control in `count` (F5 `0\|95 13 9`, control `0\|85 7 1`), `plat` (F5 `0\|byteOrder machine os osVersion platform user wordSize`, control `0\|byteOrder machine os osVersion platform threaded user wordSize`), `tmsh` (F5 `0\|0 21.1.0.1`, control `0\|1 {invalid command name "tmsh::version"}`), `ver` (F5 `0\|8.4.6 8.4 1 8.4`, control `0\|8.4.13 8.4 1 8.4`) | [check-001-tmm](../../tcl/bigip-bq-check-001-tmm.md) · [check-001-cli](../../tcl/bigip-bq-check-001-cli.md) · [check-001-iapp](../../tcl/bigip-bq-check-001-iapp.md) · [check-001-icall](../../tcl/bigip-bq-check-001-icall.md) · [check-001-tclsh84](../../tcl/bigip-bq-check-001-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Differs from the tclsh 8.4.13 control in `count` (F5 `0\|95 13 10`, control `0\|85 7 1`), `plat` (F5 `0\|byteOrder machine os osVersion platform user wordSize`, control `0\|byteOrder machine os osVersion platform threaded user wordSize`), `tmsh` (F5 `0\|0 21.1.0.1`, control `0\|1 {invalid command name "tmsh::version"}`), `ver` (F5 `0\|8.4.6 8.4 1 8.4`, control `0\|8.4.13 8.4 1 8.4`) | [check-001-tmm](../../tcl/bigip-bq-check-001-tmm.md) · [check-001-cli](../../tcl/bigip-bq-check-001-cli.md) · [check-001-iapp](../../tcl/bigip-bq-check-001-iapp.md) · [check-001-icall](../../tcl/bigip-bq-check-001-icall.md) · [check-001-tclsh84](../../tcl/bigip-bq-check-001-tclsh84.md) |

All evidence files for this question:

- [check-001-cli](../../tcl/bigip-bq-check-001-cli.md)
- [check-001-iapp](../../tcl/bigip-bq-check-001-iapp.md)
- [check-001-icall](../../tcl/bigip-bq-check-001-icall.md)
- [check-001-tclsh84](../../tcl/bigip-bq-check-001-tclsh84.md)
- [check-001-tmm](../../tcl/bigip-bq-check-001-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-001:

````markdown
#### BIGIP-NAME-001 — Interpreter identity and execution frame

- **Question.** Which Tcl does this environment report, in which namespace and at which call level does the script body run, and what is the `namespace` subcommand table?
- **Why the toolchain needs it.** Every other result is filed against this identity. `Family::F5_FORK_POINT` (`rust/tcl-dialect/src/model/family.rs`) pins the fork at 8.4.6; `BigIpExecutionContext` (`rust/tcl-dialect/src/model/bigip_execution_context.rs`) records 152 commands for TMM and 95 for the tmsh-hosted contexts.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, frame mode (`eval $bnc_s`).
- **Already on record.** 21.1.0.1: `info patchlevel` 8.4.6 in TMM, tmsh cli script, iApp implementation and iCall; `tcl_patchLevel` unset in a cli script; `namespace current` is `::script` in a cli script and `::` elsewhere (`evidence/tcl/bigip-r2286l-p-patchlevel.md`, `evidence/tcl/bigip-nh20261012repair2-tmsh-cli-script-0.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-001
    set bnc_obs {
        ver   {list [info patchlevel] [info tclversion] [info exists ::tcl_patchLevel] [package provide Tcl]}
        frame {list [namespace current] [info level]}
        count {list [llength [info commands]] [llength [info procs]] [llength [namespace children ::]]}
        nssub {catch {namespace bnq1bogus} m; set m}
        plat  {lsort [array names ::tcl_platform]}
        tmm   {list [catch {set c TMM::cmp_count; $c} n] $n}
        tmsh  {list [catch {set c tmsh::version; $c} v] $v}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `ver` | `0` `8.4.20 8.4 1 8.4` | S (tclsh 8.4.20; a BIG-IP context is expected to say 8.4.6) | 8.6.x 8.6 1 8.6.x |
| `frame` | `0` `:: 0` | S | same |
| `count` | `0`, environment-specific | n/a | environment-specific |
| `nssub` | `0` `bad option "bnq1bogus": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which` | V-ns | longer option list |
| `plat` | `0` `byteOrder machine os osVersion platform threaded user wordSize` | T84 (`evidence/tcl/bigip-r2286l-p-platform-keys.md`) | adds pointerSize and others |
| `tmm` | `0` `1 {invalid command name "TMM::cmp_count"}` | S | same |
| `tmsh` | `0` `1 {invalid command name "tmsh::version"}` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |

### 4.2 Command name resolution

All checks in this area define procs by absolute name, so that the known relative-`proc` difference in the tmsh-hosted contexts (BIGIP-NAME-041) does not hide the lookup rule under test.
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: count, plat, tmm, ver; cli script: count, frame, plat, tmsh, ver; iApp: count, plat, tmsh, ver; iCall: count, plat, tmsh, ver. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. Expected differences: F5 Tcl is 8.4.6 everywhere (control 8.4.13), TMM adds `tmmVersion` to `tcl_platform` and drops `threaded` and `user`, scriptd drops `threaded`; a `cli script` runs in `::script` at level 1.

## Still open

Nothing for 21.x.
