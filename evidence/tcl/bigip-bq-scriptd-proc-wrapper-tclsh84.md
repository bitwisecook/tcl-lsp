# scriptd's `proc` wrapper and relative proc names (tclsh 8.4.13 control)

## Question

BIGIP-NAME-041 and -043 follow-up: in every scriptd context the harness saw a relative `proc` name inside `namespace eval` create the proc in the global namespace, unlike stock Tcl 8.4 and TMM. Is that so outside the harness, for which forms, and why?

Filed under [f5-tcl-quirk-origins](../bigip/questions/f5-tcl-quirk-origins.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The same probe lines in on-box tclsh 8.4.13.

## Script

```tcl-visible
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|tclsh|$label|$value" }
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
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, on-box `tclsh8.4`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: process standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
RUN rc=0
OUT BQ|tclsh|plain|1|invalid command name "::p1"
OUT BQ|tclsh|list-form|0|::bnqz::p2 {}
OUT BQ|tclsh|variable|0|{::bnqz::v ::bnqz::w} 0
OUT BQ|tclsh|qualified-sub|0|::bnqz::inner::q {}
OUT BQ|tclsh|absolute|0|::bnqz::p4
OUT BQ|tclsh|proc-is|1|"::proc" isn't a procedure
OUT BQ|tclsh|proc-body|1|"::proc" isn't a procedure
OUT BQ|tclsh|traces|0|
OUT BQ|tclsh|clean|0|
OUT BQ|tclsh|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
