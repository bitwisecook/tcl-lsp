# BIGIP-NAME-060: In which namespace and at which call level do a cli script's `script::run`, an iApp implementation and an iCall script run, and where does a bare variable go?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-060
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`BigIpExecutionContext` distinguishes `TmshCliScript`, `IAppImplementation` and `ICallScript`; `VendorSourceNamePolicy::authored` (`rust/tcl-syntax/src/naming/vendor_source.rs`) gives each only source-level advice. The frame decides whether bare names are locals.

## What is needed

In which namespace and at which call level do a cli script's `script::run`, an iApp implementation and an iCall script run, and where does a bare variable go?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Ran; no stock control for this area (work order section 2.5). Lines: `ns` 0\|::script ::; `level` 0\|1; `frame` 0\|1 0 bnq60l {}; `ident` 0\|1 8.4.6 95; `clean` 0\| | [check-060-cli](../../tcl/bigip-bq-check-060-cli.md) · [check-060-iapp](../../tcl/bigip-bq-check-060-iapp.md) · [check-060-icall](../../tcl/bigip-bq-check-060-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Ran; no stock control for this area (work order section 2.5). Lines: `ns` 0\|:: {}; `level` 0\|0; `frame` 0\|1 1 {} bnq60l; `ident` 0\|1 8.4.6 95; `clean` 0\| | [check-060-cli](../../tcl/bigip-bq-check-060-cli.md) · [check-060-iapp](../../tcl/bigip-bq-check-060-iapp.md) · [check-060-icall](../../tcl/bigip-bq-check-060-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Ran; no stock control for this area (work order section 2.5). Lines: `ns` 0\|:: {}; `level` 0\|0; `frame` 0\|1 1 {} bnq60l; `ident` 0\|1 8.4.6 95; `clean` 0\| | [check-060-cli](../../tcl/bigip-bq-check-060-cli.md) · [check-060-iapp](../../tcl/bigip-bq-check-060-iapp.md) · [check-060-icall](../../tcl/bigip-bq-check-060-icall.md) |

All evidence files for this question:

- [check-060-cli](../../tcl/bigip-bq-check-060-cli.md)
- [check-060-iapp](../../tcl/bigip-bq-check-060-iapp.md)
- [check-060-icall](../../tcl/bigip-bq-check-060-icall.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-060:

````markdown
#### BIGIP-NAME-060 — Execution namespace and frame of tmsh-hosted scripts

- **Question.** In which namespace and at which call level do a cli script's `script::run`, an iApp implementation and an iCall script run, and where does a bare variable go?
- **Why the toolchain needs it.** `BigIpExecutionContext` distinguishes `TmshCliScript`, `IAppImplementation` and `ICallScript`; `VendorSourceNamePolicy::authored` (`rust/tcl-syntax/src/naming/vendor_source.rs`) gives each only source-level advice. The frame decides whether bare names are locals.
- **Environments.** tmsh cli script (shown); iApp implementation and iCall with the §2 wrappers, using `eval $bnc_s`.
- **Already on record.** 21.1.0.1: `namespace current` is `::script` in a cli script and `::` in iApp implementation and iCall (`evidence/tcl/bigip-nh20261012repair2-tmsh-cli-script-0.md`, `bigip-namespace-command-currency.md`). Call level and variable placement not recorded.

```tcl
cli script /Common/bnc_c60 {
proc script::run {} {
    set bnc_id BIGIP-NAME-060
    set bnc_obs {
        ns    {list [namespace current] [namespace parent]}
        level {info level}
        frame {set bnq60l 1; list [info exists bnq60l] [info exists ::bnq60l] [info locals bnq60*] [info globals bnq60*]}
        ident {list [info exists ::tcl_patchLevel] [info patchlevel] [llength [info commands]]}
        clean {catch {unset bnq60l}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `ns` | `0` `:: {}` | S (tclsh global level; a cli script is expected to say `::script ::`) | same |
| `level` | `0` `0` | S (a cli script runs inside proc `script::run`, so 1 is expected there) | same |
| `frame` | `0` `1 1 {} bnq60l` | S (global level) | same |
| `ident` | `0` `1 8.4.20 …` | S | n/a |
| `clean` | `0`, empty | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
