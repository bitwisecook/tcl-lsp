# BIGIP-NAME-024: `namespace import`, `export`, `forget` (TMM `RULE_INIT`)

## Question

Do imports create commands in the importing namespace, is re-import of the same command a no-op, and are conflicts refused without `-force`?

Selects `NativeNameProtocol::namespace_pattern_input`, `namespace_import_forces` and `namespace_export_clears` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-024](../bigip/questions/bigip-name-024.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r24 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-024
    set bnc_obs {
        def    {namespace eval ::bnq24a {namespace export p}; proc ::bnq24a::p {} {return A}; proc ::bnq24a::q {} {return Q}; namespace eval ::bnq24b {}; list}
        imp    {namespace eval ::bnq24b {namespace import ::bnq24a::*}; lsort [info commands ::bnq24b::*]}
        call   {::bnq24b::p}
        again  {namespace eval ::bnq24b {namespace import ::bnq24a::p}}
        clash  {proc ::bnq24b::q {} {return LOCAL}; namespace eval ::bnq24a {namespace export q}; namespace eval ::bnq24b {namespace import ::bnq24a::q}}
        force  {namespace eval ::bnq24b {namespace import -force ::bnq24a::q}; ::bnq24b::q}
        forget {namespace eval ::bnq24b {namespace forget ::bnq24a::p}; namespace which -command ::bnq24b::p}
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
LOG BNC|BIGIP-NAME-024|tmm0|again|1|can't import command "p": already exists
LOG BNC|BIGIP-NAME-024|tmm0|call|0|A
LOG BNC|BIGIP-NAME-024|tmm0|clash|1|can't import command "q": already exists
LOG BNC|BIGIP-NAME-024|tmm0|def|0|
LOG BNC|BIGIP-NAME-024|tmm0|force|0|Q
LOG BNC|BIGIP-NAME-024|tmm0|forget|0|
LOG BNC|BIGIP-NAME-024|tmm0|imp|0|::bnq24b::p
LOG BNC|BIGIP-NAME-024|tmm1|again|1|can't import command "p": already exists
LOG BNC|BIGIP-NAME-024|tmm1|call|0|A
LOG BNC|BIGIP-NAME-024|tmm1|clash|1|can't import command "q": already exists
LOG BNC|BIGIP-NAME-024|tmm1|def|0|
LOG BNC|BIGIP-NAME-024|tmm1|force|0|Q
LOG BNC|BIGIP-NAME-024|tmm1|forget|0|
LOG BNC|BIGIP-NAME-024|tmm1|imp|0|::bnq24b::p
LOG BNC|BIGIP-NAME-024|tmm2|again|1|can't import command "p": already exists
LOG BNC|BIGIP-NAME-024|tmm2|call|0|A
LOG BNC|BIGIP-NAME-024|tmm2|clash|1|can't import command "q": already exists
LOG BNC|BIGIP-NAME-024|tmm2|def|0|
LOG BNC|BIGIP-NAME-024|tmm2|force|0|Q
LOG BNC|BIGIP-NAME-024|tmm2|forget|0|
LOG BNC|BIGIP-NAME-024|tmm2|imp|0|::bnq24b::p
LOG BNC|BIGIP-NAME-024|tmm3|again|1|can't import command "p": already exists
LOG BNC|BIGIP-NAME-024|tmm3|call|0|A
LOG BNC|BIGIP-NAME-024|tmm3|clash|1|can't import command "q": already exists
LOG BNC|BIGIP-NAME-024|tmm3|def|0|
LOG BNC|BIGIP-NAME-024|tmm3|force|0|Q
LOG BNC|BIGIP-NAME-024|tmm3|forget|0|
LOG BNC|BIGIP-NAME-024|tmm3|imp|0|::bnq24b::p
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
