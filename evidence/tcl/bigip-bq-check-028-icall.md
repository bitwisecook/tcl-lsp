# BIGIP-NAME-028: The `global` command with plain and qualified names (iCall script)

## Question

Does `global` link a local to the global variable, and does a qualified argument create a local named after the tail?

Selects `NativeNameProtocol::variable_alias_local_input` (`rust/tcl-syntax/src/naming/native.rs`); iRules rely on `global static::x`-style declarations.

Filed under [bigip-name-028](../bigip/questions/bigip-name-028.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i28 {
  definition {
set bnc_id BIGIP-NAME-028
set bnc_obs {
        def      {set ::bnq28g G; namespace eval ::bnq28 {variable v NS}; list}
        plain    {proc ::bnq28::p {} {global bnq28g; return $bnq28g}; ::bnq28::p}
        qual     {proc ::bnq28q {} {global ::bnq28::v; return $v}; ::bnq28q}
        relq     {proc ::bnq28r {} {global bnq28::v; return $v}; ::bnq28r}
        new      {proc ::bnq28s {} {global bnq28new; set bnq28new 1}; ::bnq28s; info exists ::bnq28new}
        toplevel {global bnq28g; set bnq28g}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_14bc7360.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i28_h {
  script /Common/bnc_i28
  subscriptions { run { event-name BNC_I28 } }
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
LOG BNC|BIGIP-NAME-028|icall|def|0|
LOG BNC|BIGIP-NAME-028|icall|plain|0|G
LOG BNC|BIGIP-NAME-028|icall|qual|0|NS
LOG BNC|BIGIP-NAME-028|icall|relq|0|NS
LOG BNC|BIGIP-NAME-028|icall|new|0|1
LOG BNC|BIGIP-NAME-028|icall|toplevel|0|G
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
