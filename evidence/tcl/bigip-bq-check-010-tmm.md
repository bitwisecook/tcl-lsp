# BIGIP-NAME-010: `info commands` with qualified patterns (TMM `RULE_INIT`)

## Question

Which spelling does `info commands` return for qualified, relative-qualified, rooted and bare patterns?

Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`) and `native_qualified_inventory_report_bytes` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-010](../bigip/questions/bigip-name-010.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r10 {
when RULE_INIT {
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
LOG BNC|BIGIP-NAME-010|tmm0|bare|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm0|def|0|
LOG BNC|BIGIP-NAME-010|tmm0|innsp|0|p
LOG BNC|BIGIP-NAME-010|tmm0|inns|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm0|qual|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm0|relq|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm0|rooted|0|::bnq10g
LOG BNC|BIGIP-NAME-010|tmm1|bare|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm1|def|0|
LOG BNC|BIGIP-NAME-010|tmm1|innsp|0|p
LOG BNC|BIGIP-NAME-010|tmm1|inns|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm1|qual|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm1|relq|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm1|rooted|0|::bnq10g
LOG BNC|BIGIP-NAME-010|tmm2|bare|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm2|def|0|
LOG BNC|BIGIP-NAME-010|tmm2|innsp|0|p
LOG BNC|BIGIP-NAME-010|tmm2|inns|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm2|qual|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm2|relq|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm2|rooted|0|::bnq10g
LOG BNC|BIGIP-NAME-010|tmm3|bare|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm3|def|0|
LOG BNC|BIGIP-NAME-010|tmm3|innsp|0|p
LOG BNC|BIGIP-NAME-010|tmm3|inns|0|bnq10g
LOG BNC|BIGIP-NAME-010|tmm3|qual|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm3|relq|0|::bnq10::p ::bnq10::q
LOG BNC|BIGIP-NAME-010|tmm3|rooted|0|::bnq10g
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
