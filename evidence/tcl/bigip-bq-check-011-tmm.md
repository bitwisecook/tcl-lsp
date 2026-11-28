# BIGIP-NAME-011: `rename` to and from qualified names (TMM `RULE_INIT`)

## Question

Does `rename` move a command between namespaces, create a missing destination namespace, and report the three failure messages?

Selects `NativeNameProtocol::rename_source_input`, `rename_destination_slot` and `rename_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-011](../bigip/questions/bigip-name-011.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r11 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-011
    set bnc_obs {
        def     {namespace eval ::bnq11a {variable v A}; namespace eval ::bnq11b {variable v B}; proc ::bnq11a::p {} {variable v; return $v}; proc ::bnq11a::s {} {return S}; list}
        move    {rename ::bnq11a::p ::bnq11b::q; list [::bnq11b::q] [namespace which -command ::bnq11a::p]}
        toexist {rename ::bnq11b::q ::bnq11a::s}
        nosrc   {rename ::bnq11a::none ::bnq11a::t}
        delmiss {rename ::bnq11a::none {}}
        tonew   {rename ::bnq11a::s ::bnq11new::r; list [namespace exists ::bnq11new] [namespace which -command ::bnq11new::r]}
        delete  {rename ::bnq11b::q {}; namespace which -command ::bnq11b::q}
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
LOG BNC|BIGIP-NAME-011|tmm0|def|0|
LOG BNC|BIGIP-NAME-011|tmm0|delete|0|
LOG BNC|BIGIP-NAME-011|tmm0|delmiss|1|can't delete "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm0|move|0|B {}
LOG BNC|BIGIP-NAME-011|tmm0|nosrc|1|can't rename "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm0|toexist|1|can't rename to "::bnq11a::s": command already exists
LOG BNC|BIGIP-NAME-011|tmm0|tonew|0|1 ::bnq11new::r
LOG BNC|BIGIP-NAME-011|tmm1|def|0|
LOG BNC|BIGIP-NAME-011|tmm1|delete|0|
LOG BNC|BIGIP-NAME-011|tmm1|delmiss|1|can't delete "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm1|move|0|B {}
LOG BNC|BIGIP-NAME-011|tmm1|nosrc|1|can't rename "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm1|toexist|1|can't rename to "::bnq11a::s": command already exists
LOG BNC|BIGIP-NAME-011|tmm1|tonew|0|1 ::bnq11new::r
LOG BNC|BIGIP-NAME-011|tmm2|def|0|
LOG BNC|BIGIP-NAME-011|tmm2|delete|0|
LOG BNC|BIGIP-NAME-011|tmm2|delmiss|1|can't delete "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm2|move|0|B {}
LOG BNC|BIGIP-NAME-011|tmm2|nosrc|1|can't rename "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm2|toexist|1|can't rename to "::bnq11a::s": command already exists
LOG BNC|BIGIP-NAME-011|tmm2|tonew|0|1 ::bnq11new::r
LOG BNC|BIGIP-NAME-011|tmm3|def|0|
LOG BNC|BIGIP-NAME-011|tmm3|delete|0|
LOG BNC|BIGIP-NAME-011|tmm3|delmiss|1|can't delete "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm3|move|0|B {}
LOG BNC|BIGIP-NAME-011|tmm3|nosrc|1|can't rename "::bnq11a::none": command doesn't exist
LOG BNC|BIGIP-NAME-011|tmm3|toexist|1|can't rename to "::bnq11a::s": command already exists
LOG BNC|BIGIP-NAME-011|tmm3|tonew|0|1 ::bnq11new::r
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
