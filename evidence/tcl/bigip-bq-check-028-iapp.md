# BIGIP-NAME-028: The `global` command with plain and qualified names (iApp implementation)

## Question

Does `global` link a local to the global variable, and does a qualified argument create a local named after the tail?

Selects `NativeNameProtocol::variable_alias_local_input` (`rust/tcl-syntax/src/naming/native.rs`); iRules rely on `global static::x`-style declarations.

Filed under [bigip-name-028](../bigip/questions/bigip-name-028.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a28 {
  actions { definition {
    implementation {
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
    set bnc_f [open /var/tmp/bnc_chk_5b9d6ec6.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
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
CREATE rc=0 $ tmsh create sys application service bnc_a28_svc template /Common/bnc_a28
LOG(create) BNC|BIGIP-NAME-028|iapp|def|0|
LOG(create) BNC|BIGIP-NAME-028|iapp|plain|0|G
LOG(create) BNC|BIGIP-NAME-028|iapp|qual|0|NS
LOG(create) BNC|BIGIP-NAME-028|iapp|relq|0|NS
LOG(create) BNC|BIGIP-NAME-028|iapp|new|0|1
LOG(create) BNC|BIGIP-NAME-028|iapp|toplevel|0|G
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
