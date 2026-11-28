# scriptd's `proc` wrapper and relative proc names (iApp implementation)

## Question

BIGIP-NAME-041 and -043 follow-up: in every scriptd context the harness saw a relative `proc` name inside `namespace eval` create the proc in the global namespace, unlike stock Tcl 8.4 and TMM. Is that so outside the harness, for which forms, and why?

Filed under [f5-tcl-quirk-origins](../bigip/questions/f5-tcl-quirk-origins.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Each probe line runs in the context's top level through the probe body (`catch` per label, result emitted with `bq_emit`); commands are called through `[…]` forms and variables where the context's load-time check would refuse a literal call to a proc it cannot see.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_2c1407f8.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    plain {namespace eval ::bnqz { proc p1 {} { return [namespace current] } }; list [info commands ::bnqz::p1] [info commands ::p1] [::p1]}
    list-form {namespace eval ::bnqz [list proc p2 {} {return x}]; list [info commands ::bnqz::p2] [info commands ::p2]}
    variable {namespace eval ::bnqz { set v 1; variable w 2 }; list [lsort [info vars ::bnqz::*]] [info exists ::v]}
    qualified-sub {namespace eval ::bnqz { namespace eval inner {}; proc inner::q {} {} }; list [info commands ::bnqz::inner::q] [info commands ::inner::q]}
    absolute {namespace eval ::bnqz { proc ::bnqz::p4 {} {} }; info commands ::bnqz::p4}
    proc-is {list [info procs ::proc] [info args ::proc] [info commands ::_proc]}
    proc-body {info body ::proc}
    traces {proc ::bnqz_t {} {}; trace info execution ::bnqz_t}
    clean {foreach c {::p1 ::p2 ::bnqz_t} {catch {rename $c {}}}; catch {unset ::v}; namespace delete ::bnqz}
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
CREATE rc=0 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq⟦SPACE⟧
LOG(create) BQ|iapp|plain|0|{} ::p1 ::
LOG(create) BQ|iapp|list-form|0|{} ::p2
LOG(create) BQ|iapp|variable|0|{::bnqz::v ::bnqz::w} 0
LOG(create) BQ|iapp|qualified-sub|1|can't create procedure "inner::q": unknown namespace
LOG(create) BQ|iapp|absolute|0|::bnqz::p4
LOG(create) BQ|iapp|proc-is|0|::proc {name arglist body} ::_proc
LOG(create) BQ|iapp|proc-body|0| /    _OnProcDefine $name /    _proc $name $arglist $body /    trace add execution $name enter _OnProcExecEnter /    trace add execution $name leave _OnProcExecLeave /⟦SPACE⟧
LOG(create) BQ|iapp|traces|0|{leave _OnProcExecLeave} {enter _OnProcExecEnter}
LOG(create) BQ|iapp|clean|0|unknown command "::bnqz::p4"
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|plain|0|{} ::p1 ::
LOG BQ|iapp|list-form|0|{} ::p2
LOG BQ|iapp|variable|0|{::bnqz::v ::bnqz::w} 0
LOG BQ|iapp|qualified-sub|1|can't create procedure "inner::q": unknown namespace
LOG BQ|iapp|absolute|0|::bnqz::p4
LOG BQ|iapp|proc-is|0|::proc {name arglist body} ::_proc
LOG BQ|iapp|proc-body|0| /    _OnProcDefine $name /    _proc $name $arglist $body /    trace add execution $name enter _OnProcExecEnter /    trace add execution $name leave _OnProcExecLeave /⟦SPACE⟧
LOG BQ|iapp|traces|0|{leave _OnProcExecLeave} {enter _OnProcExecEnter}
LOG BQ|iapp|clean|0|unknown command "::bnqz::p4"
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
