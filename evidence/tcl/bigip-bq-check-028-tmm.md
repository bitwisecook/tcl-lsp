# BIGIP-NAME-028: The `global` command with plain and qualified names (TMM `RULE_INIT`)

## Question

Does `global` link a local to the global variable, and does a qualified argument create a local named after the tail?

Selects `NativeNameProtocol::variable_alias_local_input` (`rust/tcl-syntax/src/naming/native.rs`); iRules rely on `global static::x`-style declarations.

Filed under [bigip-name-028](../bigip/questions/bigip-name-028.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r28 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-028
    set bnc_obs {
        def      {set ::bnq28g G; namespace eval ::bnq28 {variable v NS}; list}
        plain    {proc ::bnq28::p {} {global bnq28g; return $bnq28g}; ::bnq28::p}
        qual     {proc ::bnq28q {} {global ::bnq28::v; return $v}; ::bnq28q}
        relq     {proc ::bnq28r {} {global bnq28::v; return $v}; ::bnq28r}
        new      {proc ::bnq28s {} {global bnq28new; set bnq28new 1}; ::bnq28s; info exists ::bnq28new}
        toplevel {global bnq28g; set bnq28g}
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
LOG BNC|BIGIP-NAME-028|tmm0|def|0|
LOG BNC|BIGIP-NAME-028|tmm0|new|0|1
LOG BNC|BIGIP-NAME-028|tmm0|plain|0|G
LOG BNC|BIGIP-NAME-028|tmm0|qual|0|NS
LOG BNC|BIGIP-NAME-028|tmm0|relq|0|NS
LOG BNC|BIGIP-NAME-028|tmm0|toplevel|0|G
LOG BNC|BIGIP-NAME-028|tmm1|def|0|
LOG BNC|BIGIP-NAME-028|tmm1|new|0|1
LOG BNC|BIGIP-NAME-028|tmm1|plain|0|G
LOG BNC|BIGIP-NAME-028|tmm1|qual|0|NS
LOG BNC|BIGIP-NAME-028|tmm1|relq|0|NS
LOG BNC|BIGIP-NAME-028|tmm1|toplevel|0|G
LOG BNC|BIGIP-NAME-028|tmm2|def|0|
LOG BNC|BIGIP-NAME-028|tmm2|new|0|1
LOG BNC|BIGIP-NAME-028|tmm2|plain|0|G
LOG BNC|BIGIP-NAME-028|tmm2|qual|0|NS
LOG BNC|BIGIP-NAME-028|tmm2|relq|0|NS
LOG BNC|BIGIP-NAME-028|tmm2|toplevel|0|G
LOG BNC|BIGIP-NAME-028|tmm3|def|0|
LOG BNC|BIGIP-NAME-028|tmm3|new|0|1
LOG BNC|BIGIP-NAME-028|tmm3|plain|0|G
LOG BNC|BIGIP-NAME-028|tmm3|qual|0|NS
LOG BNC|BIGIP-NAME-028|tmm3|relq|0|NS
LOG BNC|BIGIP-NAME-028|tmm3|toplevel|0|G
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
