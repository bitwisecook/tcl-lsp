# BIGIP-NAME-064: Under which names does an iApp implementation see an APL field `section.field`: `$::section__field`, the bare name, colon-run spellings? Is it a global variable?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-064
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`apl_name_to_tcl_var` and `tcl_var_to_apl_name` (`bigip-conf-rs/crates/bigip-conf/src/apl/variable_names.rs`) map `section.field` to `::section__field`; iApp diagnostics for undefined and unused fields depend on it. The mapping is a convention in the code, not a measurement (`experiments/name-handling/apl-source-variable-geometry/f5-questions.md`).

## What is needed

Under which names does an iApp implementation see an APL field `section.field`: `$::section__field`, the bare name, colon-run spellings? Is it a global variable?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Ran; no stock control for this area (work order section 2.5). Lines: `abs` 0\|ROOT; `triple` 0\|ROOT; `bare` 0\|ROOT; `dollar` 0\|ROOT,ROOT; `vars` 0\|::basic__addr basic__addr {}; `where` 0\|::basic__addr 0 :: 0 | [check-064-iapp](../../tcl/bigip-bq-check-064-iapp.md) |

All evidence files for this question:

- [check-064-iapp](../../tcl/bigip-bq-check-064-iapp.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-064:

````markdown
#### BIGIP-NAME-064 — APL fields as Tcl variables in an iApp implementation

- **Question.** Under which names does an iApp implementation see an APL field `section.field`: `$::section__field`, the bare name, colon-run spellings? Is it a global variable?
- **Why the toolchain needs it.** `apl_name_to_tcl_var` and `tcl_var_to_apl_name` (`bigip-conf-rs/crates/bigip-conf/src/apl/variable_names.rs`) map `section.field` to `::section__field`; iApp diagnostics for undefined and unused fields depend on it. The mapping is a convention in the code, not a measurement (`experiments/name-handling/apl-source-variable-geometry/f5-questions.md`).
- **Environments.** iApp implementation (template with a presentation section and a service that supplies the value).
- **Already on record.** Not measured. iApp implementation runs in namespace `::` on 21.1.0.1.

Adjust the presentation and `variables` syntax if this build rejects them, and return the exact text that loaded:

```tcl
sys application template /Common/bnc_a64 {
  actions { definition {
    implementation {
        set bnc_id BIGIP-NAME-064
        set bnc_obs {
            abs    {set ::basic__addr}
            triple {set :::basic__addr}
            bare   {set basic__addr}
            dollar {set r "$::basic__addr,${::basic__addr}"}
            vars   {list [info vars ::basic__*] [info globals basic__*] [info locals basic__*]}
            where  {list [namespace which -variable ::basic__addr] [namespace exists ::basic] [namespace current] [info level]}
            inproc {proc ::bnq64p {} {return $::basic__addr}; set r [::bnq64p]; rename ::bnq64p {}; set r}
            absent {info exists ::basic__nosuch}
        }
        foreach {bnc_l bnc_s} $bnc_obs {
            set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
            tmsh::log err "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"
        }
    }
    presentation {
        section basic {
            string addr
        }
    }
  } }
}
sys application service /Common/bnc_a64_svc {
  template /Common/bnc_a64
  variables { basic__addr { value ROOT } }
}
```

**Expected.** No Tcl 8.4 equivalent. The convention in the code predicts `abs` `0|ROOT`; if the variable is an ordinary global and the implementation runs at the global level, `triple`, `bare` and `inproc` are also `ROOT`, `vars` lists `::basic__addr basic__addr {}`, and `where` starts with `::basic__addr 0 ::`.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
