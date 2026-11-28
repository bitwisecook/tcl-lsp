# BIGIP-NAME-006: Trailing `::` names the empty-named command (iCall script)

## Question

Does `ns::` (any number of trailing colons) name the command whose simple name is the empty string in `ns`?

Selects `ends_with_separator` and `written_command_tail` (`rust/tcl-syntax/src/naming.rs`) and the empty-tail slot in `NativeNameProtocol::command_lookup_slot` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-006](../bigip/questions/bigip-name-006.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i6 {
  definition {
set bnc_id BIGIP-NAME-006
set bnc_obs {
        def   {namespace eval ::bnq6 {}; proc ::bnq6:: {} {return EMPTYTAIL}; list}
        two   {::bnq6::}
        three {::bnq6:::}
        rel   {bnq6::}
        which {namespace which -command ::bnq6::}
        info  {info commands ::bnq6::*}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_f4b675cb.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i6_h {
  script /Common/bnc_i6
  subscriptions { run { event-name BNC_I6 } }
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
LOG BNC|BIGIP-NAME-006|icall|def|0|
LOG BNC|BIGIP-NAME-006|icall|two|0|EMPTYTAIL
LOG BNC|BIGIP-NAME-006|icall|three|0|EMPTYTAIL
LOG BNC|BIGIP-NAME-006|icall|rel|0|EMPTYTAIL
LOG BNC|BIGIP-NAME-006|icall|which|0|::bnq6::
LOG BNC|BIGIP-NAME-006|icall|info|0|::bnq6::
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
