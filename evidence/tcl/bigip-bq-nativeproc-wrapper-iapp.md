# scriptd `proc` wrapper and namespace placement (iApp implementation)

## Question

Is `proc` in this context the native Tcl command or a Tcl procedure wrapping it, and if it is a wrapper, which namespace does a bare `proc name` inside `namespace eval ::ns { … }` create its command in? With the native command restored (`rename ::proc ::bnc6_f5_proc; rename ::_proc ::proc`), does the same definition land in `::ns`?

This decides why `package require tcltest` fails or half-loads in the scriptd contexts (`can't read "debug"`, `invalid command name "ProcessCmdLineArgs"`): tcltest defines its commands with bare `proc` inside `namespace eval tcltest`. For the LSP it decides where a bare `proc` in a namespace body defines its command in tmsh `cli script`, iApp and iCall code. The result is for this release and these contexts only.

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md).

## Assumptions

Run on 2026-12-07 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Each labelled script runs under `catch` from a variable in the probe frame (`lab.probe_body`). Command names made by the probe are `::bnc6_*`; the namespace `::bnc6_ns` is deleted by the probe. `pre` and `post` show the interpreter before and after.

## Script

```tcl-visible
sys application template /Common/bnc6_np_a {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_362a6f3c.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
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
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
    }
    presentation {

    }
  } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
CREATE rc=0 $ tmsh -q create sys application service bnc6_np_a_svc template /Common/bnc6_np_a⟦SPACE⟧
LOG(create) BQ|iapp|pre|0|0 {} {} :: 0
LOG(create) BQ|iapp|f5-proc-kind|0|1 1 {::_OnProcDefine ::_OnProcExecEnter ::_OnProcExecLeave ::__expand_macro_slave_interp__ ::_proc}
LOG(create) BQ|iapp|f5-proc-args|0|name arglist body
LOG(create) BQ|iapp|f5-proc-body|0| /    _OnProcDefine $name /    _proc $name $arglist $body /    trace add execution $name enter _OnProcExecEnter /    trace add execution $name leave _OnProcExecLeave /⟦SPACE⟧
LOG(create) BQ|iapp|f5-ondefine-body|1|"::_OnProcDefine" isn't a procedure
LOG(create) BQ|iapp|f5-onenter-body|1|"::_OnProcExecEnter" isn't a procedure
LOG(create) BQ|iapp|f5-onleave-body|1|"::_OnProcExecLeave" isn't a procedure
LOG(create) BQ|iapp|f5-bare-in-ns|0|::bnc6_inner {}
LOG(create) BQ|iapp|f5-bare-traces|0|{leave _OnProcExecLeave} {enter _OnProcExecEnter}
LOG(create) BQ|iapp|f5-abs-in-ns|0|::bnc6_ns::bnc6_abs {}
LOG(create) BQ|iapp|f5-rel-in-ns|0|::bnc6_ns::bnc6_rel {}
LOG(create) BQ|iapp|f5-cleanup|0|0 {}
LOG(create) BQ|iapp|restore-native|0|0 ::proc {} ::bnc6_f5_proc
LOG(create) BQ|iapp|native-proc-body|1|"::proc" isn't a procedure
LOG(create) BQ|iapp|native-bare-in-ns|0|{} ::bnc6_ns::bnc6_inner inner
LOG(create) BQ|iapp|native-bare-traces|0|
LOG(create) BQ|iapp|native-rel-in-ns|1|can't create procedure "bnc6_ns::bnc6_rel": unknown namespace
LOG(create) BQ|iapp|native-cleanup|0|0 ::bnc6_f5_proc
LOG(create) BQ|iapp|put-back-f5|0|1 1 {}
LOG(create) BQ|iapp|post|0|0 {}
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|pre|0|0 {} {} :: 0
LOG BQ|iapp|f5-proc-kind|0|1 1 {::_OnProcDefine ::_OnProcExecEnter ::_OnProcExecLeave ::__expand_macro_slave_interp__ ::_proc}
LOG BQ|iapp|f5-proc-args|0|name arglist body
LOG BQ|iapp|f5-proc-body|0| /    _OnProcDefine $name /    _proc $name $arglist $body /    trace add execution $name enter _OnProcExecEnter /    trace add execution $name leave _OnProcExecLeave /⟦SPACE⟧
LOG BQ|iapp|f5-ondefine-body|1|"::_OnProcDefine" isn't a procedure
LOG BQ|iapp|f5-onenter-body|1|"::_OnProcExecEnter" isn't a procedure
LOG BQ|iapp|f5-onleave-body|1|"::_OnProcExecLeave" isn't a procedure
LOG BQ|iapp|f5-bare-in-ns|0|::bnc6_inner {}
LOG BQ|iapp|f5-bare-traces|0|{leave _OnProcExecLeave} {enter _OnProcExecEnter}
LOG BQ|iapp|f5-abs-in-ns|0|::bnc6_ns::bnc6_abs {}
LOG BQ|iapp|f5-rel-in-ns|0|::bnc6_ns::bnc6_rel {}
LOG BQ|iapp|f5-cleanup|0|0 {}
LOG BQ|iapp|restore-native|0|0 ::proc {} ::bnc6_f5_proc
LOG BQ|iapp|native-proc-body|1|"::proc" isn't a procedure
LOG BQ|iapp|native-bare-in-ns|0|{} ::bnc6_ns::bnc6_inner inner
LOG BQ|iapp|native-bare-traces|0|
LOG BQ|iapp|native-rel-in-ns|1|can't create procedure "bnc6_ns::bnc6_rel": unknown namespace
LOG BQ|iapp|native-cleanup|0|0 ::bnc6_f5_proc
LOG BQ|iapp|put-back-f5|0|1 1 {}
LOG BQ|iapp|post|0|0 {}
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
