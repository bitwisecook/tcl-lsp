# BIGIP-NAME-023: `namespace code` and `namespace inscope` (TMM `RULE_INIT`)

## Question

Does `namespace code` capture the defining namespace, and how does `namespace inscope` pass extra arguments and report a missing namespace?

Callback prefixes are resolved by the analyser from the captured namespace; the missing-namespace wording is the `Operation::Inscope` branch of `report_native_namespace_operation_error`.

Filed under [bigip-name-023](../bigip/questions/bigip-name-023.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r23 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-023
    set bnc_obs {
        def  {namespace eval ::bnq23 {}; proc ::bnq23::bnq23p {a} {return [list NS $a]}; proc ::bnq23p {a} {return [list GLOBAL $a]}; list}
        code {namespace eval ::bnq23 {namespace code {bnq23p X}}}
        run  {eval [namespace eval ::bnq23 {namespace code {bnq23p X}}]}
        insc {namespace inscope ::bnq23 bnq23p {Y Z}}
        miss {namespace inscope ::bnq23none {set x}}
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
LOG BNC|BIGIP-NAME-023|tmm0|code|0|::namespace inscope ::bnq23 {bnq23p X}
LOG BNC|BIGIP-NAME-023|tmm0|def|0|
LOG BNC|BIGIP-NAME-023|tmm0|insc|0|NS {Y Z}
LOG BNC|BIGIP-NAME-023|tmm0|miss|1|unknown namespace "::bnq23none" in inscope namespace command
LOG BNC|BIGIP-NAME-023|tmm0|run|0|NS X
LOG BNC|BIGIP-NAME-023|tmm1|code|0|::namespace inscope ::bnq23 {bnq23p X}
LOG BNC|BIGIP-NAME-023|tmm1|def|0|
LOG BNC|BIGIP-NAME-023|tmm1|insc|0|NS {Y Z}
LOG BNC|BIGIP-NAME-023|tmm1|miss|1|unknown namespace "::bnq23none" in inscope namespace command
LOG BNC|BIGIP-NAME-023|tmm1|run|0|NS X
LOG BNC|BIGIP-NAME-023|tmm2|code|0|::namespace inscope ::bnq23 {bnq23p X}
LOG BNC|BIGIP-NAME-023|tmm2|def|0|
LOG BNC|BIGIP-NAME-023|tmm2|insc|0|NS {Y Z}
LOG BNC|BIGIP-NAME-023|tmm2|miss|1|unknown namespace "::bnq23none" in inscope namespace command
LOG BNC|BIGIP-NAME-023|tmm2|run|0|NS X
LOG BNC|BIGIP-NAME-023|tmm3|code|0|::namespace inscope ::bnq23 {bnq23p X}
LOG BNC|BIGIP-NAME-023|tmm3|def|0|
LOG BNC|BIGIP-NAME-023|tmm3|insc|0|NS {Y Z}
LOG BNC|BIGIP-NAME-023|tmm3|miss|1|unknown namespace "::bnq23none" in inscope namespace command
LOG BNC|BIGIP-NAME-023|tmm3|run|0|NS X
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
