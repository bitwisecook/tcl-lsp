# BIGIP-NAME-026: Unqualified variables inside `namespace eval`: global fallback and creation (TMM `RULE_INIT`)

## Question

Inside `namespace eval`, does an unqualified read fall back to the global variable, does a write to an existing global go through to it, and is a new variable created in the namespace?

This is the TIP 278 axis (`8.4-8.6` against `9.0+` columns in `variable_resolution_vectors.txt`), selected through `tcl_dialect::VariableLookupPolicy` and `source_variable_name_is_frame_local` (`rust/tcl-syntax/src/naming.rs`). F5 is assumed to keep the 8.x fallback.

Filed under [bigip-name-026](../bigip/questions/bigip-name-026.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r26 {
when RULE_INIT {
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
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BNC|BIGIP-NAME-026|tmm0|create|0|1 0
LOG BNC|BIGIP-NAME-026|tmm0|def|0|
LOG BNC|BIGIP-NAME-026|tmm0|exists|0|1
LOG BNC|BIGIP-NAME-026|tmm0|read|0|GLOBAL
LOG BNC|BIGIP-NAME-026|tmm0|which|0|::bnq26g
LOG BNC|BIGIP-NAME-026|tmm0|write|0|CHANGED 0
LOG BNC|BIGIP-NAME-026|tmm1|create|0|1 0
LOG BNC|BIGIP-NAME-026|tmm1|def|0|
LOG BNC|BIGIP-NAME-026|tmm1|exists|0|1
LOG BNC|BIGIP-NAME-026|tmm1|read|0|GLOBAL
LOG BNC|BIGIP-NAME-026|tmm1|which|0|::bnq26g
LOG BNC|BIGIP-NAME-026|tmm1|write|0|CHANGED 0
LOG BNC|BIGIP-NAME-026|tmm2|create|0|1 0
LOG BNC|BIGIP-NAME-026|tmm2|def|0|
LOG BNC|BIGIP-NAME-026|tmm2|exists|0|1
LOG BNC|BIGIP-NAME-026|tmm2|read|0|GLOBAL
LOG BNC|BIGIP-NAME-026|tmm2|which|0|::bnq26g
LOG BNC|BIGIP-NAME-026|tmm2|write|0|CHANGED 0
LOG BNC|BIGIP-NAME-026|tmm3|create|0|1 0
LOG BNC|BIGIP-NAME-026|tmm3|def|0|
LOG BNC|BIGIP-NAME-026|tmm3|exists|0|1
LOG BNC|BIGIP-NAME-026|tmm3|read|0|GLOBAL
LOG BNC|BIGIP-NAME-026|tmm3|which|0|::bnq26g
LOG BNC|BIGIP-NAME-026|tmm3|write|0|CHANGED 0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
