# BIGIP-NAME-026: Unqualified variables inside `namespace eval`: global fallback and creation (iApp implementation)

## Question

Inside `namespace eval`, does an unqualified read fall back to the global variable, does a write to an existing global go through to it, and is a new variable created in the namespace?

This is the TIP 278 axis (`8.4-8.6` against `9.0+` columns in `variable_resolution_vectors.txt`), selected through `tcl_dialect::VariableLookupPolicy` and `source_variable_name_is_frame_local` (`rust/tcl-syntax/src/naming.rs`). F5 is assumed to keep the 8.x fallback.

Filed under [bigip-name-026](../bigip/questions/bigip-name-026.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a26 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-026
set bnc_obs {
        def    {set ::bnq26g GLOBAL; namespace eval ::bnq26 {}; list}
        read   {namespace eval ::bnq26 {set bnq26g}}
        exists {namespace eval ::bnq26 {info exists bnq26g}}
        which  {namespace eval ::bnq26 {namespace which -variable bnq26g}}
        write  {namespace eval ::bnq26 {set bnq26g CHANGED}; list $::bnq26g [info exists ::bnq26::bnq26g]}
        create {namespace eval ::bnq26 {set bnq26new 1}; list [info exists ::bnq26::bnq26new] [info exists ::bnq26new]}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_45c0971e.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a26_svc template /Common/bnc_a26
LOG(create) BNC|BIGIP-NAME-026|iapp|def|0|
LOG(create) BNC|BIGIP-NAME-026|iapp|read|0|GLOBAL
LOG(create) BNC|BIGIP-NAME-026|iapp|exists|0|1
LOG(create) BNC|BIGIP-NAME-026|iapp|which|0|::bnq26g
LOG(create) BNC|BIGIP-NAME-026|iapp|write|0|CHANGED 0
LOG(create) BNC|BIGIP-NAME-026|iapp|create|0|1 0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
