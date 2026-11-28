# Where does a top-level iRule `proc` live, and can it be invoked without `call` (BIGIP-NAME-045)?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-045 and section 6 item 6; `experiments/name-handling/f5/REQUEST.md` F5-N11
- **Waiting on it:** `docs/design/contracts/namespace-model.md` section 3 (says `::my_irule::my_helper`); `rust/tcl-registry/src/commands/irules/call.rs`; the workspace proc index
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The contract and the measurements disagree.

## What is needed

The check's seven observations plus qualified `call` forms.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | `call` works (`info level` 1); `namespace which` is empty for every spelling; `info commands`/`info procs` do not list it; no `::bnc_ra`, `::Common` or `::Common::bnc_ra` namespace; invoking `bnq45who` or `::bnc_ra::bnq45who` directly is `invalid command name`; `call` does not find a proc created at run time (`proc bnq45dyn not found`); `call /Common/bnc_ra::bnq45who` and `call bnc_ra::bnq45who` work. Inside, `namespace current` is `::` and `info level` 0. | [name-045-top-level-proc-home](../../tcl/bigip-bq-name-045-top-level-proc-home.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | A top-level proc named like a Tcl or F5 command (`log`, `pool`, `b64encode`, `lsearch`, `string`) does not shadow the native; `call NAME` reaches the proc. | [shadow-a-top-level-proc-b64encode](../../tcl/bigip-bq-shadow-a-top-level-proc-b64encode.md) · [shadow-a-top-level-proc-string](../../tcl/bigip-bq-shadow-a-top-level-proc-string.md) |

All evidence files for this question:

- [name-045-top-level-proc-home](../../tcl/bigip-bq-name-045-top-level-proc-home.md)
- [shadow-a-top-level-proc-b64encode](../../tcl/bigip-bq-shadow-a-top-level-proc-b64encode.md)
- [shadow-a-top-level-proc-string](../../tcl/bigip-bq-shadow-a-top-level-proc-string.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 6:

```markdown
6. **Rule procs and Tcl namespaces.** `docs/design/contracts/namespace-model.md`
   §3 says a proc in rule `my_irule` becomes `::my_irule::my_helper`; the
   measurements say the proc runs in `::` and is invisible to
   `namespace which`. Which statement should the code follow until
   BIGIP-NAME-045 is run?
```

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-045:

````markdown
#### BIGIP-NAME-045 — Where a top-level iRule `proc` lives

- **Question.** Is a `proc` written at the top level of an iRule an ordinary Tcl command, and in which namespace? Can it be invoked without `call`, and does `call` see procs defined at run time?
- **Why the toolchain needs it.** `docs/design/contracts/namespace-model.md` §3 states that a proc in rule `my_irule` becomes `::my_irule::my_helper`; the `call` spec (`rust/tcl-registry/src/commands/irules/call.rs`) and the workspace proc index are documented against that model. Earlier measurements point the other way.
- **Environments.** TMM `RULE_INIT`.
- **Already on record.** 21.1.0.1 build 0.0.26: `namespace current` inside a rule proc is `::`; `namespace which -command` is empty for every `call` target; `call` does not find a proc defined at run time (`proc … not found`) (`docs/design/analysis/name-resolution-proofs/bigip-procedure-owner-route.md`, `docs/design/f5/bigip-irule-parser-measurements.md` §4b).

Rule `/Common/bnc_r45` (complete rule body shown inside its `ltm rule` stanza):

```tcl
ltm rule /Common/bnc_r45 {
proc bnq45who {} { return [list [info level] [llength [info commands bnq45who]]] }
when RULE_INIT {
    set bnc_id BIGIP-NAME-045
    set bnc_obs {
        viacall {call bnq45who}
        which   {list [namespace which -command bnq45who] [namespace which -command ::bnq45who] [namespace which -command ::bnc_r45::bnq45who]}
        listed  {list [info commands bnq45who] [info procs bnq45who] [info commands ::bnc_r45::*] [info procs ::bnc_r45::*]}
        nsex    {list [namespace exists ::bnc_r45] [namespace exists ::Common] [namespace exists ::Common::bnc_r45]}
        direct  {set h bnq45who; $h}
        qualdir {set h ::bnc_r45::bnq45who; $h}
        dyn     {set d {proc ::bnq45dyn {} {return DYN}}; uplevel #0 $d; set r [list [catch {call bnq45dyn} m] $m [catch {set h bnq45dyn; $h} m2] $m2]; rename ::bnq45dyn {}; set r}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

**Expected.** No Tcl 8.4 equivalent. If rule procs were ordinary procs in a namespace named after the rule (the `namespace-model.md` reading), `which` would end with `::bnc_r45::bnq45who`, `nsex` would start with `1`, and `qualdir` would succeed. The earlier measurements predict `which` = `{} {} {}`, and `dyn` = `1 {proc bnq45dyn not found …} 0 DYN`. Record all seven lines.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Rule procs live in a separate per-rule table reached only through `call`, not in any Tcl namespace. `namespace-model.md` section 3 is wrong for TMM; the code should follow the measurement.

## Still open

Nothing for 21.x; cross-rule `call` forms are answered in [f5-name-handling-request](f5-name-handling-request.md) (F5-N11).
