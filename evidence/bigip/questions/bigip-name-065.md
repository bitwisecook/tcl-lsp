# BIGIP-NAME-065: How are fields with underscores, nested tables and colliding names published as Tcl variables?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-065
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`tcl_var_to_apl_name` splits at `__`; a field that itself contains `__` or a table makes the reverse mapping ambiguous, and the code declines some of these (`bigip-conf-rs/crates/bigip-conf/src/apl/variable_names.rs`).

## What is needed

How are fields with underscores, nested tables and colliding names published as Tcl variables?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Ran; no stock control for this area (work order section 2.5). Lines: `netvars` 0\|::net__member__addr ::net__member_addr; `under` 0\|1 1; `values` 0\|0 ONE 0 TWO; `tblvars` 0\|::tls__members; `tbl` 0\|1 0 0 {{{ /     port 443 / }}}; `tblcol` 0\|0 1 {can't read "::tls__members__port": no such variable} | [check-065-iapp](../../tcl/bigip-bq-check-065-iapp.md) |

All evidence files for this question:

- [check-065-iapp](../../tcl/bigip-bq-check-065-iapp.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-065:

````markdown
#### BIGIP-NAME-065 — `__` section separators, tables and name collisions in APL variables

- **Question.** How are fields with underscores, nested tables and colliding names published as Tcl variables?
- **Why the toolchain needs it.** `tcl_var_to_apl_name` splits at `__`; a field that itself contains `__` or a table makes the reverse mapping ambiguous, and the code declines some of these (`bigip-conf-rs/crates/bigip-conf/src/apl/variable_names.rs`).
- **Environments.** iApp implementation.
- **Already on record.** Not measured. The question list is in `experiments/name-handling/apl-source-variable-geometry/f5-questions.md`.

Adjust the presentation, `variables` and `tables` syntax if this build rejects them, and return the exact text that loaded:

```tcl
sys application template /Common/bnc_a65 {
  actions { definition {
    implementation {
        set bnc_id BIGIP-NAME-065
        set bnc_obs {
            netvars {lsort [info vars ::net__*]}
            under   {list [info exists ::net__member_addr] [info exists ::net__member__addr]}
            values  {list [catch {set ::net__member_addr} a] $a [catch {set ::net__member__addr} b] $b}
            tblvars {lsort [info vars ::tls__*]}
            tbl     {list [info exists ::tls__members] [array exists ::tls__members] [catch {set ::tls__members} m] $m}
            tblcol  {list [info exists ::tls__members__port] [catch {set ::tls__members__port} m] $m}
        }
        foreach {bnc_l bnc_s} $bnc_obs {
            set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
            tmsh::log err "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"
        }
    }
    presentation {
        section net {
            string member_addr
            string member__addr
        }
        section tls {
            table members {
                string port
            }
        }
    }
  } }
}
sys application service /Common/bnc_a65_svc {
  template /Common/bnc_a65
  variables {
    net__member_addr { value ONE }
    net__member__addr { value TWO }
  }
  tables {
    tls__members {
      column-names { port }
      rows { { row { 443 } } }
    }
  }
}
```

**Expected.** No Tcl 8.4 equivalent and no prediction: record whether the template loads, every line, and the exact template and service text.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
