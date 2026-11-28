# BIGIP-NAME-018: `namespace current`, `parent`, `children` and their missing-namespace messages (TMM `RULE_INIT`)

## Question

What do the three queries return, and which wording does a missing namespace produce?

`report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`) has an 8.4-only `legacy` branch: `unknown namespace "…" in namespace <sub> command`. 8.5 and later say `namespace "…" not found`. F5 is assumed to use the 8.4 wording.

Filed under [bigip-name-018](../bigip/questions/bigip-name-018.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r18 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-018
    set bnc_obs {
        def     {namespace eval ::bnq18::kid {}; list}
        cur     {namespace eval ::bnq18::kid {list [namespace current] [namespace parent]}}
        parg    {list [namespace parent ::bnq18::kid] [namespace parent ::bnq18] [namespace parent ::]}
        kids    {list [namespace children ::bnq18] [namespace children :: ::bnq18*] [namespace children ::bnq18::kid]}
        parmiss {namespace parent ::bnq18::none}
        kidmiss {namespace children ::bnq18::none}
        relmiss {namespace eval ::bnq18 {namespace children none}}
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
LOG BNC|BIGIP-NAME-018|tmm0|cur|0|::bnq18::kid ::bnq18
LOG BNC|BIGIP-NAME-018|tmm0|def|0|
LOG BNC|BIGIP-NAME-018|tmm0|kidmiss|1|unknown namespace "::bnq18::none" in namespace children command
LOG BNC|BIGIP-NAME-018|tmm0|kids|0|::bnq18::kid ::bnq18 {}
LOG BNC|BIGIP-NAME-018|tmm0|parg|0|::bnq18 :: {}
LOG BNC|BIGIP-NAME-018|tmm0|parmiss|1|unknown namespace "::bnq18::none" in namespace parent command
LOG BNC|BIGIP-NAME-018|tmm0|relmiss|1|unknown namespace "none" in namespace children command
LOG BNC|BIGIP-NAME-018|tmm1|cur|0|::bnq18::kid ::bnq18
LOG BNC|BIGIP-NAME-018|tmm1|def|0|
LOG BNC|BIGIP-NAME-018|tmm1|kidmiss|1|unknown namespace "::bnq18::none" in namespace children command
LOG BNC|BIGIP-NAME-018|tmm1|kids|0|::bnq18::kid ::bnq18 {}
LOG BNC|BIGIP-NAME-018|tmm1|parg|0|::bnq18 :: {}
LOG BNC|BIGIP-NAME-018|tmm1|parmiss|1|unknown namespace "::bnq18::none" in namespace parent command
LOG BNC|BIGIP-NAME-018|tmm1|relmiss|1|unknown namespace "none" in namespace children command
LOG BNC|BIGIP-NAME-018|tmm2|cur|0|::bnq18::kid ::bnq18
LOG BNC|BIGIP-NAME-018|tmm2|def|0|
LOG BNC|BIGIP-NAME-018|tmm2|kidmiss|1|unknown namespace "::bnq18::none" in namespace children command
LOG BNC|BIGIP-NAME-018|tmm2|kids|0|::bnq18::kid ::bnq18 {}
LOG BNC|BIGIP-NAME-018|tmm2|parg|0|::bnq18 :: {}
LOG BNC|BIGIP-NAME-018|tmm2|parmiss|1|unknown namespace "::bnq18::none" in namespace parent command
LOG BNC|BIGIP-NAME-018|tmm2|relmiss|1|unknown namespace "none" in namespace children command
LOG BNC|BIGIP-NAME-018|tmm3|cur|0|::bnq18::kid ::bnq18
LOG BNC|BIGIP-NAME-018|tmm3|def|0|
LOG BNC|BIGIP-NAME-018|tmm3|kidmiss|1|unknown namespace "::bnq18::none" in namespace children command
LOG BNC|BIGIP-NAME-018|tmm3|kids|0|::bnq18::kid ::bnq18 {}
LOG BNC|BIGIP-NAME-018|tmm3|parg|0|::bnq18 :: {}
LOG BNC|BIGIP-NAME-018|tmm3|parmiss|1|unknown namespace "::bnq18::none" in namespace parent command
LOG BNC|BIGIP-NAME-018|tmm3|relmiss|1|unknown namespace "none" in namespace children command
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
