# BIGIP-NAME-004: Relative-qualified command names (iCall script)

## Question

Is `ns::cmd` tried under the current namespace, then under `::`, and does an existing but empty qualifier namespace fail to commit the lookup?

Selects the two-base expansion in `command_lookup_bases` / `command_resolution_candidates` (`rust/tcl-syntax/src/naming.rs`).

Filed under [bigip-name-004](../bigip/questions/bigip-name-004.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i4 {
  definition {
set bnc_id BIGIP-NAME-004
set bnc_obs {
        def  {namespace eval ::bnq4::bnq4in {}; namespace eval ::bnq4in {}; proc ::bnq4::bnq4in::p {} {return NESTED}; proc ::bnq4in::p {} {return ROOTED}; proc ::bnq4in::q {} {return ROOTQ}; list}
        near {namespace eval ::bnq4 {bnq4in::p}}
        far  {namespace eval ::bnq4 {bnq4in::q}}
        none {namespace eval ::bnq4 {bnq4in::z}}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_185cdabb.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i4_h {
  script /Common/bnc_i4
  subscriptions { run { event-name BNC_I4 } }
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
LOG BNC|BIGIP-NAME-004|icall|def|0|
LOG BNC|BIGIP-NAME-004|icall|near|0|NESTED
LOG BNC|BIGIP-NAME-004|icall|far|0|ROOTQ
LOG BNC|BIGIP-NAME-004|icall|none|1|invalid command name "bnq4in::z"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
