# BIGIP-NAME-037: Which characters end an unbraced `$name` (TMM `RULE_INIT`)

## Question

Does an unbraced name consist of ASCII letters, digits, underscore and runs of two or more colons, with a single colon ending it?

`VarSyntax::Tcl` (`rust/tcl-dialect/src/grammar.rs`) and `is_bare_var_name` (`rust/tcl-syntax/src/naming.rs`).

Filed under [bigip-name-037](../bigip/questions/bigip-name-037.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r37 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-037
    set bnc_obs {
        def    {set bnq37 V; set bnq37_x U; namespace eval ::bnq37n {variable v NV; variable w NW}; list}
        under  {set r "$bnq37_x,$bnq37-x,$bnq37.x"}
        colon1 {set r "$bnq37:b"}
        colon2 {set r "$bnq37n::v"}
        colon3 {set r "$bnq37n:::v"}
        trail  {set r "$bnq37n::"}
        lead   {set r "$::bnq37,${::bnq37}"}
        chain  {set r "$::bnq37n::v$::bnq37n::w"}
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
LOG BNC|BIGIP-NAME-037|tmm0|chain|0|NVNW
LOG BNC|BIGIP-NAME-037|tmm0|colon1|0|V:b
LOG BNC|BIGIP-NAME-037|tmm0|colon2|0|NV
LOG BNC|BIGIP-NAME-037|tmm0|colon3|0|NV
LOG BNC|BIGIP-NAME-037|tmm0|def|0|
LOG BNC|BIGIP-NAME-037|tmm0|lead|0|V,V
LOG BNC|BIGIP-NAME-037|tmm0|trail|1|can't read "bnq37n::": no such variable
LOG BNC|BIGIP-NAME-037|tmm0|under|0|U,V-x,V.x
LOG BNC|BIGIP-NAME-037|tmm1|chain|0|NVNW
LOG BNC|BIGIP-NAME-037|tmm1|colon1|0|V:b
LOG BNC|BIGIP-NAME-037|tmm1|colon2|0|NV
LOG BNC|BIGIP-NAME-037|tmm1|colon3|0|NV
LOG BNC|BIGIP-NAME-037|tmm1|def|0|
LOG BNC|BIGIP-NAME-037|tmm1|lead|0|V,V
LOG BNC|BIGIP-NAME-037|tmm1|trail|1|can't read "bnq37n::": no such variable
LOG BNC|BIGIP-NAME-037|tmm1|under|0|U,V-x,V.x
LOG BNC|BIGIP-NAME-037|tmm2|chain|0|NVNW
LOG BNC|BIGIP-NAME-037|tmm2|colon1|0|V:b
LOG BNC|BIGIP-NAME-037|tmm2|colon2|0|NV
LOG BNC|BIGIP-NAME-037|tmm2|colon3|0|NV
LOG BNC|BIGIP-NAME-037|tmm2|def|0|
LOG BNC|BIGIP-NAME-037|tmm2|lead|0|V,V
LOG BNC|BIGIP-NAME-037|tmm2|trail|1|can't read "bnq37n::": no such variable
LOG BNC|BIGIP-NAME-037|tmm2|under|0|U,V-x,V.x
LOG BNC|BIGIP-NAME-037|tmm3|chain|0|NVNW
LOG BNC|BIGIP-NAME-037|tmm3|colon1|0|V:b
LOG BNC|BIGIP-NAME-037|tmm3|colon2|0|NV
LOG BNC|BIGIP-NAME-037|tmm3|colon3|0|NV
LOG BNC|BIGIP-NAME-037|tmm3|def|0|
LOG BNC|BIGIP-NAME-037|tmm3|lead|0|V,V
LOG BNC|BIGIP-NAME-037|tmm3|trail|1|can't read "bnq37n::": no such variable
LOG BNC|BIGIP-NAME-037|tmm3|under|0|U,V-x,V.x
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
