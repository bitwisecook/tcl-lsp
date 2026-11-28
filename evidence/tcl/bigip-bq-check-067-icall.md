# BIGIP-NAME-067: tmsh object field names with `tmsh::get_field_value` (iCall script)

## Question

Are tmsh object and field names opaque strings (hyphens, slashes) rather than Tcl names, and does the optional variable argument create a variable in the caller's frame?

The registry gives `tmsh::get_field_value <object> <field_name>` (`rust/tcl-registry/src/commands/iapps/tmsh__get_field_value.rs`) no variable-name role; a third, variable-name argument would need one.

Filed under [bigip-name-067](../bigip/questions/bigip-name-067.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i67 {
  definition {
set bnc_id BIGIP-NAME-067
set bnc_obs {
        obj     {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; list [tmsh::get_type $o] [tmsh::get_name $o]}
        field   {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; tmsh::get_field_value $o hostname}
        missing {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; tmsh::get_field_value $o bnq67-none}
        intovar {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; set n [tmsh::get_field_value $o hostname bnq67v]; list $n [info exists bnq67v] [info exists ::bnq67v]}
        clean   {catch {unset bnq67v}; catch {unset o}; catch {unset n}; list}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_6a00ec59.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i67_h {
  script /Common/bnc_i67
  subscriptions { run { event-name BNC_I67 } }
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
LOG BNC|BIGIP-NAME-067|icall|obj|0|{sys global-settings} {}
LOG BNC|BIGIP-NAME-067|icall|field|0|bigip.bitwisecook.org
LOG BNC|BIGIP-NAME-067|icall|missing|1|field not present: "bnq67-none"
LOG BNC|BIGIP-NAME-067|icall|intovar|0|1 1 1
LOG BNC|BIGIP-NAME-067|icall|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
