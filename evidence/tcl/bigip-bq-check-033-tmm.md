# BIGIP-NAME-033: `info exists`, `info vars`, `info globals` with qualified names and patterns (TMM `RULE_INIT`)

## Question

Which spellings do the variable inventory commands accept and return?

Drives `NativeNameProtocol::namespace_variable_query_input` (`rust/tcl-syntax/src/naming/native.rs`) and `original_namespace_variable_snapshot_support` (`rust/tcl-syntax/src/naming/script_namespace_snapshot.rs`).

Filed under [bigip-name-033](../bigip/questions/bigip-name-033.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r33 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-033
    set bnc_obs {
        def     {namespace eval ::bnq33 {variable bnq33a 1; variable bnq33arr; set bnq33arr(k) 1}; set ::bnq33g 1; list}
        exists  {list [info exists ::bnq33::bnq33a] [info exists bnq33::bnq33a] [info exists ::bnq33::bnq33arr(k)] [info exists ::bnq33::bnq33arr(z)] [info exists ::bnq33::none] [info exists ::bnq33none::x]}
        vars    {lsort [info vars ::bnq33::*]}
        relv    {lsort [info vars bnq33::*]}
        glob    {list [info vars bnq33g] [info vars ::bnq33g]}
        inns    {namespace eval ::bnq33 {lsort [info vars bnq33*]}}
        globals {list [info globals bnq33g] [info globals ::bnq33g] [info globals :bnq33g]}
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
LOG BNC|BIGIP-NAME-033|tmm0|def|0|
LOG BNC|BIGIP-NAME-033|tmm0|exists|0|1 1 1 0 0 0
LOG BNC|BIGIP-NAME-033|tmm0|globals|0|bnq33g {} {}
LOG BNC|BIGIP-NAME-033|tmm0|glob|0|bnq33g ::bnq33g
LOG BNC|BIGIP-NAME-033|tmm0|inns|0|bnq33a bnq33arr bnq33g
LOG BNC|BIGIP-NAME-033|tmm0|relv|0|::bnq33::bnq33a ::bnq33::bnq33arr
LOG BNC|BIGIP-NAME-033|tmm0|vars|0|::bnq33::bnq33a ::bnq33::bnq33arr
LOG BNC|BIGIP-NAME-033|tmm1|def|0|
LOG BNC|BIGIP-NAME-033|tmm1|exists|0|1 1 1 0 0 0
LOG BNC|BIGIP-NAME-033|tmm1|globals|0|bnq33g {} {}
LOG BNC|BIGIP-NAME-033|tmm1|glob|0|bnq33g ::bnq33g
LOG BNC|BIGIP-NAME-033|tmm1|inns|0|bnq33a bnq33arr bnq33g
LOG BNC|BIGIP-NAME-033|tmm1|relv|0|::bnq33::bnq33a ::bnq33::bnq33arr
LOG BNC|BIGIP-NAME-033|tmm1|vars|0|::bnq33::bnq33a ::bnq33::bnq33arr
LOG BNC|BIGIP-NAME-033|tmm2|def|0|
LOG BNC|BIGIP-NAME-033|tmm2|exists|0|1 1 1 0 0 0
LOG BNC|BIGIP-NAME-033|tmm2|globals|0|bnq33g {} {}
LOG BNC|BIGIP-NAME-033|tmm2|glob|0|bnq33g ::bnq33g
LOG BNC|BIGIP-NAME-033|tmm2|inns|0|bnq33a bnq33arr bnq33g
LOG BNC|BIGIP-NAME-033|tmm2|relv|0|::bnq33::bnq33a ::bnq33::bnq33arr
LOG BNC|BIGIP-NAME-033|tmm2|vars|0|::bnq33::bnq33a ::bnq33::bnq33arr
LOG BNC|BIGIP-NAME-033|tmm3|def|0|
LOG BNC|BIGIP-NAME-033|tmm3|exists|0|1 1 1 0 0 0
LOG BNC|BIGIP-NAME-033|tmm3|globals|0|bnq33g {} {}
LOG BNC|BIGIP-NAME-033|tmm3|glob|0|bnq33g ::bnq33g
LOG BNC|BIGIP-NAME-033|tmm3|inns|0|bnq33a bnq33arr bnq33g
LOG BNC|BIGIP-NAME-033|tmm3|relv|0|::bnq33::bnq33a ::bnq33::bnq33arr
LOG BNC|BIGIP-NAME-033|tmm3|vars|0|::bnq33::bnq33a ::bnq33::bnq33arr
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
