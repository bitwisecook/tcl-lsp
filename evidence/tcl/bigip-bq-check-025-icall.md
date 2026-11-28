# BIGIP-NAME-025: Qualified variable names: read, write, missing parent (iCall script)

## Question

Do `::ns::v`, `ns::v` and colon-run spellings address the namespace variable, and what are the missing-variable and missing-namespace messages?

Selects `NativeNameProtocol::variable_root_input` and `report_native_variable_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`) and `is_qualified` (`rust/tcl-syntax/src/naming.rs`).

Filed under [bigip-name-025](../bigip/questions/bigip-name-025.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i25 {
  definition {
set bnc_id BIGIP-NAME-025
set bnc_obs {
        def    {namespace eval ::bnq25 {variable v NSVAL}; set ::bnq25g GVAL; list}
        abs    {set ::bnq25::v}
        rel    {set bnq25::v}
        dollar {list $::bnq25::v $bnq25::v ${::bnq25::v} $::bnq25g}
        wr     {set ::bnq25::w 5; set bnq25::w}
        nopar  {set ::bnq25none::x 1}
        rdmiss {set ::bnq25::none}
        triple {set ::bnq25:::v}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_757ce618.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i25_h {
  script /Common/bnc_i25
  subscriptions { run { event-name BNC_I25 } }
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
LOG BNC|BIGIP-NAME-025|icall|def|0|
LOG BNC|BIGIP-NAME-025|icall|abs|0|NSVAL
LOG BNC|BIGIP-NAME-025|icall|rel|0|NSVAL
LOG BNC|BIGIP-NAME-025|icall|dollar|0|NSVAL NSVAL NSVAL GVAL
LOG BNC|BIGIP-NAME-025|icall|wr|0|5
LOG BNC|BIGIP-NAME-025|icall|nopar|1|can't set "::bnq25none::x": parent namespace doesn't exist
LOG BNC|BIGIP-NAME-025|icall|rdmiss|1|can't read "::bnq25::none": no such variable
LOG BNC|BIGIP-NAME-025|icall|triple|0|NSVAL
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
