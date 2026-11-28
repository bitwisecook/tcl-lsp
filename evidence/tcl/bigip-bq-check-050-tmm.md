# BIGIP-NAME-050: Bare variables in `RULE_INIT` (TMM `RULE_INIT`)

## Question

Does the `RULE_INIT` body run at the global level, and is a bare variable set there a global variable?

Decides whether names in `RULE_INIT` are frame-local or global for the analyser (`source_variable_name_is_frame_local`, `rust/tcl-syntax/src/naming.rs`) and whether `MeasuredBigIpNameScope` needs a `RULE_INIT` member.

Filed under [bigip-name-050](../bigip/questions/bigip-name-050.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r50 {
when RULE_INIT {
    set bnq50bare BARE
    set bnc_id BIGIP-NAME-050
    set bnc_obs {
        frame  {list [info level] [namespace current]}
        local  {list [info exists bnq50bare] [info locals bnq50*] [info vars bnq50*] [info globals bnq50*]}
        global {uplevel #0 {list [info exists bnq50bare] [info exists ::bnq50bare] [info level]}}
        upl    {uplevel #0 {set bnq50g G}; list [info exists bnq50g] [info exists ::bnq50g]}
        clean  {catch {unset bnq50bare}; catch {unset ::bnq50g}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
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
LOG BNC|BIGIP-NAME-050|tmm0|clean|0|
LOG BNC|BIGIP-NAME-050|tmm0|frame|0|0 ::
LOG BNC|BIGIP-NAME-050|tmm0|global|0|1 1 0
LOG BNC|BIGIP-NAME-050|tmm0|local|0|1 {} bnq50bare bnq50bare
LOG BNC|BIGIP-NAME-050|tmm0|upl|0|1 1
LOG BNC|BIGIP-NAME-050|tmm1|clean|0|
LOG BNC|BIGIP-NAME-050|tmm1|frame|0|0 ::
LOG BNC|BIGIP-NAME-050|tmm1|global|0|1 1 0
LOG BNC|BIGIP-NAME-050|tmm1|local|0|1 {} bnq50bare bnq50bare
LOG BNC|BIGIP-NAME-050|tmm1|upl|0|1 1
LOG BNC|BIGIP-NAME-050|tmm2|clean|0|
LOG BNC|BIGIP-NAME-050|tmm2|frame|0|0 ::
LOG BNC|BIGIP-NAME-050|tmm2|global|0|1 1 0
LOG BNC|BIGIP-NAME-050|tmm2|local|0|1 {} bnq50bare bnq50bare
LOG BNC|BIGIP-NAME-050|tmm2|upl|0|1 1
LOG BNC|BIGIP-NAME-050|tmm3|clean|0|
LOG BNC|BIGIP-NAME-050|tmm3|frame|0|0 ::
LOG BNC|BIGIP-NAME-050|tmm3|global|0|1 1 0
LOG BNC|BIGIP-NAME-050|tmm3|local|0|1 {} bnq50bare bnq50bare
LOG BNC|BIGIP-NAME-050|tmm3|upl|0|1 1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
