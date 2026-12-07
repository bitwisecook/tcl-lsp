# scriptd `proc` wrapper and namespace placement (TMM `RULE_INIT`)

## Question

Is `proc` in this context the native Tcl command or a Tcl procedure wrapping it, and if it is a wrapper, which namespace does a bare `proc name` inside `namespace eval ::ns { … }` create its command in? With the native command restored (`rename ::proc ::bnc6_f5_proc; rename ::_proc ::proc`), does the same definition land in `::ns`?

This decides why `package require tcltest` fails or half-loads in the scriptd contexts (`can't read "debug"`, `invalid command name "ProcessCmdLineArgs"`): tcltest defines its commands with bare `proc` inside `namespace eval tcltest`. For the LSP it decides where a bare `proc` in a namespace body defines its command in tmsh `cli script`, iApp and iCall code. The result is for this release and these contexts only.

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md).

## Assumptions

Run on 2026-12-07 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Each labelled script runs under `catch` from a variable in the probe frame (`lab.probe_body`). Command names made by the probe are `::bnc6_*`; the namespace `::bnc6_ns` is deleted by the probe. `pre` and `post` show the interpreter before and after. TMM has no `::_proc`: the probe's first `rename ::proc ::bnc6_f5_proc` succeeded and the second rename failed, and because the TMM Tcl interpreters keep state after the rule is deleted, every TMM was left with `::proc` renamed to `::bnc6_f5_proc`. A second rule (`bigip-bq-nativeproc-wrapper-tmm-repair`) put it back within a minute. The `native-*` and `put-back-f5` rows here are therefore not native-proc observations.

## Script

```tcl-visible
ltm rule /Common/bnc6_np_r {
when RULE_INIT {
set bq_obs {
    pre {list [namespace exists ::bnc6_ns] [info commands ::bnc6_*] [package provide tcltest] [namespace current] [info level]}
    f5-proc-kind {list [llength [info procs ::proc]] [llength [info commands ::_proc]] [lsort [info commands ::_*]]}
    f5-proc-args {info args ::proc}
    f5-proc-body {info body ::proc}
    f5-ondefine-body {info body ::_OnProcDefine}
    f5-onenter-body {info body ::_OnProcExecEnter}
    f5-onleave-body {info body ::_OnProcExecLeave}
    f5-bare-in-ns {namespace eval ::bnc6_ns {proc bnc6_inner {} {return inner}}; list [info commands ::bnc6_inner] [info commands ::bnc6_ns::bnc6_inner]}
    f5-bare-traces {trace info execution ::bnc6_inner}
    f5-abs-in-ns {namespace eval ::bnc6_ns {proc ::bnc6_ns::bnc6_abs {} {return abs}}; list [info commands ::bnc6_ns::bnc6_abs] [info commands ::bnc6_abs]}
    f5-rel-in-ns {namespace eval ::bnc6_ns {proc bnc6_ns::bnc6_rel {} {return rel}}; list [info commands ::bnc6_ns::bnc6_rel] [info commands ::bnc6_ns::bnc6_ns::bnc6_rel]}
    f5-cleanup {foreach c {::bnc6_inner ::bnc6_ns::bnc6_inner} {if {[llength [info commands $c]]} {rename $c {}}}; namespace delete ::bnc6_ns; list [namespace exists ::bnc6_ns] [info commands ::bnc6_*]}
    restore-native {rename ::proc ::bnc6_f5_proc; rename ::_proc ::proc; list [llength [info procs ::proc]] [info commands ::proc] [info commands ::_proc] [info commands ::bnc6_f5_proc]}
    native-proc-body {info body ::proc}
    native-bare-in-ns {namespace eval ::bnc6_ns {proc bnc6_inner {} {return inner}}; list [info commands ::bnc6_inner] [info commands ::bnc6_ns::bnc6_inner] [::bnc6_ns::bnc6_inner]}
    native-bare-traces {trace info execution ::bnc6_ns::bnc6_inner}
    native-rel-in-ns {namespace eval ::bnc6_ns {proc bnc6_ns::bnc6_rel {} {return rel}}; list [info commands ::bnc6_ns::bnc6_rel] [info commands ::bnc6_ns::bnc6_ns::bnc6_rel]}
    native-cleanup {namespace delete ::bnc6_ns; foreach c {::bnc6_inner} {if {[llength [info commands $c]]} {rename $c {}}}; list [namespace exists ::bnc6_ns] [info commands ::bnc6_*]}
    put-back-f5 {rename ::proc ::_proc; rename ::bnc6_f5_proc ::proc; list [llength [info procs ::proc]] [llength [info commands ::_proc]] [info commands ::bnc6_*]}
    post {list [string equal [info body ::proc] {}] [info commands ::bnc6_*]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l| $bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l#$bq_i|$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
log local0. "BQ|tmm[TMM::cmp_unit]|done|1"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BQ|tmm0|done|1
LOG BQ|tmm0|f5-abs-in-ns| 0|::bnc6_ns::bnc6_abs {}
LOG BQ|tmm0|f5-bare-in-ns| 0|{} ::bnc6_ns::bnc6_inner
LOG BQ|tmm0|f5-bare-traces| 1|unknown command "::bnc6_inner"
LOG BQ|tmm0|f5-cleanup| 0|0 {}
LOG BQ|tmm0|f5-ondefine-body| 1|"::_OnProcDefine" isn't a procedure
LOG BQ|tmm0|f5-onenter-body| 1|"::_OnProcExecEnter" isn't a procedure
LOG BQ|tmm0|f5-onleave-body| 1|"::_OnProcExecLeave" isn't a procedure
LOG BQ|tmm0|f5-proc-args| 1|"::proc" isn't a procedure
LOG BQ|tmm0|f5-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm0|f5-proc-kind| 0|0 0 {}
LOG BQ|tmm0|f5-rel-in-ns| 1|can't create procedure "bnc6_ns::bnc6_rel": unknown namespace
LOG BQ|tmm0|native-bare-in-ns| 1|invalid command name "proc"
LOG BQ|tmm0|native-bare-traces| 1|unknown command "::bnc6_ns::bnc6_inner"
LOG BQ|tmm0|native-cleanup| 0|0 ::bnc6_f5_proc
LOG BQ|tmm0|native-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm0|native-rel-in-ns| 1|invalid command name "proc"
LOG BQ|tmm0|post| 1|"::proc" isn't a procedure
LOG BQ|tmm0|pre| 0|0 {} {} :: 0
LOG BQ|tmm0|put-back-f5| 1|can't rename "::proc": command doesn't exist
LOG BQ|tmm0|restore-native| 1|can't rename "::_proc": command doesn't exist
LOG BQ|tmm1|done|1
LOG BQ|tmm1|f5-abs-in-ns| 0|::bnc6_ns::bnc6_abs {}
LOG BQ|tmm1|f5-bare-in-ns| 0|{} ::bnc6_ns::bnc6_inner
LOG BQ|tmm1|f5-bare-traces| 1|unknown command "::bnc6_inner"
LOG BQ|tmm1|f5-cleanup| 0|0 {}
LOG BQ|tmm1|f5-ondefine-body| 1|"::_OnProcDefine" isn't a procedure
LOG BQ|tmm1|f5-onenter-body| 1|"::_OnProcExecEnter" isn't a procedure
LOG BQ|tmm1|f5-onleave-body| 1|"::_OnProcExecLeave" isn't a procedure
LOG BQ|tmm1|f5-proc-args| 1|"::proc" isn't a procedure
LOG BQ|tmm1|f5-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm1|f5-proc-kind| 0|0 0 {}
LOG BQ|tmm1|f5-rel-in-ns| 1|can't create procedure "bnc6_ns::bnc6_rel": unknown namespace
LOG BQ|tmm1|native-bare-in-ns| 1|invalid command name "proc"
LOG BQ|tmm1|native-bare-traces| 1|unknown command "::bnc6_ns::bnc6_inner"
LOG BQ|tmm1|native-cleanup| 0|0 ::bnc6_f5_proc
LOG BQ|tmm1|native-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm1|native-rel-in-ns| 1|invalid command name "proc"
LOG BQ|tmm1|post| 1|"::proc" isn't a procedure
LOG BQ|tmm1|pre| 0|0 {} {} :: 0
LOG BQ|tmm1|put-back-f5| 1|can't rename "::proc": command doesn't exist
LOG BQ|tmm1|restore-native| 1|can't rename "::_proc": command doesn't exist
LOG BQ|tmm2|done|1
LOG BQ|tmm2|f5-abs-in-ns| 0|::bnc6_ns::bnc6_abs {}
LOG BQ|tmm2|f5-bare-in-ns| 0|{} ::bnc6_ns::bnc6_inner
LOG BQ|tmm2|f5-bare-traces| 1|unknown command "::bnc6_inner"
LOG BQ|tmm2|f5-cleanup| 0|0 {}
LOG BQ|tmm2|f5-ondefine-body| 1|"::_OnProcDefine" isn't a procedure
LOG BQ|tmm2|f5-onenter-body| 1|"::_OnProcExecEnter" isn't a procedure
LOG BQ|tmm2|f5-onleave-body| 1|"::_OnProcExecLeave" isn't a procedure
LOG BQ|tmm2|f5-proc-args| 1|"::proc" isn't a procedure
LOG BQ|tmm2|f5-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm2|f5-proc-kind| 0|0 0 {}
LOG BQ|tmm2|f5-rel-in-ns| 1|can't create procedure "bnc6_ns::bnc6_rel": unknown namespace
LOG BQ|tmm2|native-bare-in-ns| 1|invalid command name "proc"
LOG BQ|tmm2|native-bare-traces| 1|unknown command "::bnc6_ns::bnc6_inner"
LOG BQ|tmm2|native-cleanup| 0|0 ::bnc6_f5_proc
LOG BQ|tmm2|native-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm2|native-rel-in-ns| 1|invalid command name "proc"
LOG BQ|tmm2|post| 1|"::proc" isn't a procedure
LOG BQ|tmm2|pre| 0|0 {} {} :: 0
LOG BQ|tmm2|put-back-f5| 1|can't rename "::proc": command doesn't exist
LOG BQ|tmm2|restore-native| 1|can't rename "::_proc": command doesn't exist
LOG BQ|tmm3|done|1
LOG BQ|tmm3|f5-abs-in-ns| 0|::bnc6_ns::bnc6_abs {}
LOG BQ|tmm3|f5-bare-in-ns| 0|{} ::bnc6_ns::bnc6_inner
LOG BQ|tmm3|f5-bare-traces| 1|unknown command "::bnc6_inner"
LOG BQ|tmm3|f5-cleanup| 0|0 {}
LOG BQ|tmm3|f5-ondefine-body| 1|"::_OnProcDefine" isn't a procedure
LOG BQ|tmm3|f5-onenter-body| 1|"::_OnProcExecEnter" isn't a procedure
LOG BQ|tmm3|f5-onleave-body| 1|"::_OnProcExecLeave" isn't a procedure
LOG BQ|tmm3|f5-proc-args| 1|"::proc" isn't a procedure
LOG BQ|tmm3|f5-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm3|f5-proc-kind| 0|0 0 {}
LOG BQ|tmm3|f5-rel-in-ns| 1|can't create procedure "bnc6_ns::bnc6_rel": unknown namespace
LOG BQ|tmm3|native-bare-in-ns| 1|invalid command name "proc"
LOG BQ|tmm3|native-bare-traces| 1|unknown command "::bnc6_ns::bnc6_inner"
LOG BQ|tmm3|native-cleanup| 0|0 ::bnc6_f5_proc
LOG BQ|tmm3|native-proc-body| 1|"::proc" isn't a procedure
LOG BQ|tmm3|native-rel-in-ns| 1|invalid command name "proc"
LOG BQ|tmm3|post| 1|"::proc" isn't a procedure
LOG BQ|tmm3|pre| 0|0 {} {} :: 0
LOG BQ|tmm3|put-back-f5| 1|can't rename "::proc": command doesn't exist
LOG BQ|tmm3|restore-native| 1|can't rename "::_proc": command doesn't exist
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
