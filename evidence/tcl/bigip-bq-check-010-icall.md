# BIGIP-NAME-010: `info commands` with qualified patterns (iCall script)

## Question

Which spelling does `info commands` return for qualified, relative-qualified, rooted and bare patterns?

Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`) and `native_qualified_inventory_report_bytes` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-010](../bigip/questions/bigip-name-010.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i10 {
  definition {
set bnc_id BIGIP-NAME-010
set bnc_obs {
        def    {namespace eval ::bnq10 {}; proc ::bnq10::p {} {}; proc ::bnq10::q {} {}; proc ::bnq10g {} {}; list}
        qual   {lsort [info commands ::bnq10::*]}
        relq   {lsort [info commands bnq10::*]}
        bare   {info commands bnq10g}
        rooted {info commands ::bnq10g}
        inns   {namespace eval ::bnq10 {lsort [info commands bnq10*]}}
        innsp  {namespace eval ::bnq10 {info commands p}}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_eb0be394.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i10_h {
  script /Common/bnc_i10
  subscriptions { run { event-name BNC_I10 } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iCall script

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh generate sys icall event`, lines the script appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BNC|BIGIP-NAME-010|icall|def|0|
LOG BNC|BIGIP-NAME-010|icall|qual|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|icall|relq|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|icall|bare|0|bnq10g
LOG BNC|BIGIP-NAME-010|icall|rooted|0|::bnq10g
LOG BNC|BIGIP-NAME-010|icall|inns|0|bnq10g
LOG BNC|BIGIP-NAME-010|icall|innsp|0|p
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
