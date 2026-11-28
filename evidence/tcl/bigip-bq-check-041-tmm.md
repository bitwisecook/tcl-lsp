# BIGIP-NAME-041: `proc` with a relative name inside `namespace eval` (TMM `RULE_INIT`)

## Question

Is a relative `proc` name created in the namespace the `namespace eval` entered?

This is the definition-site rule every consumer uses to qualify a proc (`NativeNameProtocol::command_publication_input`). It is already known to differ in the tmsh-hosted contexts, which `BigIpExecutionContext` does not yet express.

Filed under [bigip-name-041](../bigip/questions/bigip-name-041.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r41 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-041
    set bnc_obs {
        def    {namespace eval ::bnq41 {proc bnq41p {} {return [namespace current]}}; list}
        where  {list [namespace which -command ::bnq41::bnq41p] [namespace which -command ::bnq41p]}
        call   {list [catch {::bnq41::bnq41p} a] $a [catch {::bnq41p} b] $b}
        qualin {namespace eval ::bnq41 {namespace eval bnq41sub {}; proc bnq41sub::bnq41q {} {return Q}}; list [namespace which -command ::bnq41::bnq41sub::bnq41q] [namespace which -command ::bnq41sub::bnq41q] [namespace which -command ::bnq41q]}
        absin  {namespace eval ::bnq41 {proc ::bnq41r {} {return [namespace current]}}; ::bnq41r}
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
LOG BNC|BIGIP-NAME-041|tmm0|absin|0|::
LOG BNC|BIGIP-NAME-041|tmm0|call|0|0 ::bnq41 1 {invalid command name "::bnq41p"}
LOG BNC|BIGIP-NAME-041|tmm0|def|0|
LOG BNC|BIGIP-NAME-041|tmm0|qualin|0|::bnq41::bnq41sub::bnq41q {} {}
LOG BNC|BIGIP-NAME-041|tmm0|where|0|::bnq41::bnq41p {}
LOG BNC|BIGIP-NAME-041|tmm1|absin|0|::
LOG BNC|BIGIP-NAME-041|tmm1|call|0|0 ::bnq41 1 {invalid command name "::bnq41p"}
LOG BNC|BIGIP-NAME-041|tmm1|def|0|
LOG BNC|BIGIP-NAME-041|tmm1|qualin|0|::bnq41::bnq41sub::bnq41q {} {}
LOG BNC|BIGIP-NAME-041|tmm1|where|0|::bnq41::bnq41p {}
LOG BNC|BIGIP-NAME-041|tmm2|absin|0|::
LOG BNC|BIGIP-NAME-041|tmm2|call|0|0 ::bnq41 1 {invalid command name "::bnq41p"}
LOG BNC|BIGIP-NAME-041|tmm2|def|0|
LOG BNC|BIGIP-NAME-041|tmm2|qualin|0|::bnq41::bnq41sub::bnq41q {} {}
LOG BNC|BIGIP-NAME-041|tmm2|where|0|::bnq41::bnq41p {}
LOG BNC|BIGIP-NAME-041|tmm3|absin|0|::
LOG BNC|BIGIP-NAME-041|tmm3|call|0|0 ::bnq41 1 {invalid command name "::bnq41p"}
LOG BNC|BIGIP-NAME-041|tmm3|def|0|
LOG BNC|BIGIP-NAME-041|tmm3|qualin|0|::bnq41::bnq41sub::bnq41q {} {}
LOG BNC|BIGIP-NAME-041|tmm3|where|0|::bnq41::bnq41p {}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
