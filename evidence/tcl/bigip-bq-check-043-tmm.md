# BIGIP-NAME-043: `proc` defined inside a proc; redefinition (TMM `RULE_INIT`)

## Question

Is a relative `proc` name defined while a proc body runs created in that proc's namespace, and does redefinition replace the command?

Same publication rule as BIGIP-NAME-041, reached from a call frame instead of `namespace eval`.

Filed under [bigip-name-043](../bigip/questions/bigip-name-043.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r43 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-043
    set bnc_obs {
        inner    {proc ::bnq43o {} {proc ::bnq43i {} {return IN}; ::bnq43i}; ::bnq43o}
        innerrel {namespace eval ::bnq43 {}; proc ::bnq43::o {} {proc bnq43d {} {return [namespace current]}; bnq43d}; list [::bnq43::o] [namespace which -command ::bnq43::bnq43d] [namespace which -command ::bnq43d]}
        redef    {proc ::bnq43r {} {return one}; proc ::bnq43r {} {return two}; ::bnq43r}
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
LOG BNC|BIGIP-NAME-043|tmm0|innerrel|0|::bnq43 ::bnq43::bnq43d {}
LOG BNC|BIGIP-NAME-043|tmm0|inner|0|IN
LOG BNC|BIGIP-NAME-043|tmm0|redef|0|two
LOG BNC|BIGIP-NAME-043|tmm1|innerrel|0|::bnq43 ::bnq43::bnq43d {}
LOG BNC|BIGIP-NAME-043|tmm1|inner|0|IN
LOG BNC|BIGIP-NAME-043|tmm1|redef|0|two
LOG BNC|BIGIP-NAME-043|tmm2|innerrel|0|::bnq43 ::bnq43::bnq43d {}
LOG BNC|BIGIP-NAME-043|tmm2|inner|0|IN
LOG BNC|BIGIP-NAME-043|tmm2|redef|0|two
LOG BNC|BIGIP-NAME-043|tmm3|innerrel|0|::bnq43 ::bnq43::bnq43d {}
LOG BNC|BIGIP-NAME-043|tmm3|inner|0|IN
LOG BNC|BIGIP-NAME-043|tmm3|redef|0|two
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
