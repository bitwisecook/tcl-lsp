# BIGIP-NAME-012: `interp alias` names and target anchoring (TMM `RULE_INIT`)

## Question

Is an alias created at the written qualified name (creating a missing namespace), and is a relative target resolved from the global namespace when the alias is invoked?

Selects `NativeNameProtocol::alias_publication_input`, `alias_publication_slot` and `alias_target_string_precedes_capture` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-012](../bigip/questions/bigip-name-012.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r12 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-012
    set bnc_obs {
        def    {namespace eval ::bnq12 {}; proc ::bnq12::bnq12t {args} {return [list LOCAL $args]}; proc ::bnq12t {args} {return [list GLOBAL $args]}; list}
        mk     {interp alias {} ::bnq12::a {} ::bnq12::bnq12t fixed}
        call   {::bnq12::a x}
        query  {interp alias {} ::bnq12::a}
        anchor {namespace eval ::bnq12 {interp alias {} ::bnq12::b {} bnq12t}; namespace eval ::bnq12 {::bnq12::b}}
        newns  {interp alias {} ::bnq12new::c {} ::bnq12t; list [namespace exists ::bnq12new] [::bnq12new::c]}
        gone   {interp alias {} ::bnq12::a {}; namespace which -command ::bnq12::a}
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
LOG BNC|BIGIP-NAME-012|tmm0|anchor|0|GLOBAL {}
LOG BNC|BIGIP-NAME-012|tmm0|call|0|LOCAL {fixed x}
LOG BNC|BIGIP-NAME-012|tmm0|def|0|
LOG BNC|BIGIP-NAME-012|tmm0|gone|0|
LOG BNC|BIGIP-NAME-012|tmm0|mk|0|::bnq12::a
LOG BNC|BIGIP-NAME-012|tmm0|newns|0|1 {GLOBAL {}}
LOG BNC|BIGIP-NAME-012|tmm0|query|0|::bnq12::bnq12t fixed
LOG BNC|BIGIP-NAME-012|tmm1|anchor|0|GLOBAL {}
LOG BNC|BIGIP-NAME-012|tmm1|call|0|LOCAL {fixed x}
LOG BNC|BIGIP-NAME-012|tmm1|def|0|
LOG BNC|BIGIP-NAME-012|tmm1|gone|0|
LOG BNC|BIGIP-NAME-012|tmm1|mk|0|::bnq12::a
LOG BNC|BIGIP-NAME-012|tmm1|newns|0|1 {GLOBAL {}}
LOG BNC|BIGIP-NAME-012|tmm1|query|0|::bnq12::bnq12t fixed
LOG BNC|BIGIP-NAME-012|tmm2|anchor|0|GLOBAL {}
LOG BNC|BIGIP-NAME-012|tmm2|call|0|LOCAL {fixed x}
LOG BNC|BIGIP-NAME-012|tmm2|def|0|
LOG BNC|BIGIP-NAME-012|tmm2|gone|0|
LOG BNC|BIGIP-NAME-012|tmm2|mk|0|::bnq12::a
LOG BNC|BIGIP-NAME-012|tmm2|newns|0|1 {GLOBAL {}}
LOG BNC|BIGIP-NAME-012|tmm2|query|0|::bnq12::bnq12t fixed
LOG BNC|BIGIP-NAME-012|tmm3|anchor|0|GLOBAL {}
LOG BNC|BIGIP-NAME-012|tmm3|call|0|LOCAL {fixed x}
LOG BNC|BIGIP-NAME-012|tmm3|def|0|
LOG BNC|BIGIP-NAME-012|tmm3|gone|0|
LOG BNC|BIGIP-NAME-012|tmm3|mk|0|::bnq12::a
LOG BNC|BIGIP-NAME-012|tmm3|newns|0|1 {GLOBAL {}}
LOG BNC|BIGIP-NAME-012|tmm3|query|0|::bnq12::bnq12t fixed
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
