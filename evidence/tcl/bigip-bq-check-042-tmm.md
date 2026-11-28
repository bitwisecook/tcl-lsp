# BIGIP-NAME-042: `info procs`, `info args`, `info body`, `info default` with qualified names (TMM `RULE_INIT`)

## Question

Do the proc introspection commands accept qualified names and patterns, and which spelling does `info procs` return?

Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`).

Filed under [bigip-name-042](../bigip/questions/bigip-name-042.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r42 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-042
    set bnc_obs {
        def     {namespace eval ::bnq42 {}; proc ::bnq42::p {a {b 2} args} {return body}; proc ::bnq42g {x} {return g}; list}
        procs   {lsort [info procs ::bnq42::*]}
        bare    {list [info procs bnq42g] [info procs ::bnq42g]}
        inns    {namespace eval ::bnq42 {info procs p}}
        args    {info args ::bnq42::p}
        body    {info body ::bnq42::p}
        deflt   {list [info default ::bnq42::p b d] $d}
        notproc {info body ::bnq42::none}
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
LOG BNC|BIGIP-NAME-042|tmm0|args|0|a b args
LOG BNC|BIGIP-NAME-042|tmm0|bare|0|bnq42g ::bnq42g
LOG BNC|BIGIP-NAME-042|tmm0|body|0|return body
LOG BNC|BIGIP-NAME-042|tmm0|deflt|0|1 2
LOG BNC|BIGIP-NAME-042|tmm0|def|0|
LOG BNC|BIGIP-NAME-042|tmm0|inns|0|p
LOG BNC|BIGIP-NAME-042|tmm0|notproc|1|"::bnq42::none" isn't a procedure
LOG BNC|BIGIP-NAME-042|tmm0|procs|0|::bnq42::p
LOG BNC|BIGIP-NAME-042|tmm1|args|0|a b args
LOG BNC|BIGIP-NAME-042|tmm1|bare|0|bnq42g ::bnq42g
LOG BNC|BIGIP-NAME-042|tmm1|body|0|return body
LOG BNC|BIGIP-NAME-042|tmm1|deflt|0|1 2
LOG BNC|BIGIP-NAME-042|tmm1|def|0|
LOG BNC|BIGIP-NAME-042|tmm1|inns|0|p
LOG BNC|BIGIP-NAME-042|tmm1|notproc|1|"::bnq42::none" isn't a procedure
LOG BNC|BIGIP-NAME-042|tmm1|procs|0|::bnq42::p
LOG BNC|BIGIP-NAME-042|tmm2|args|0|a b args
LOG BNC|BIGIP-NAME-042|tmm2|bare|0|bnq42g ::bnq42g
LOG BNC|BIGIP-NAME-042|tmm2|body|0|return body
LOG BNC|BIGIP-NAME-042|tmm2|deflt|0|1 2
LOG BNC|BIGIP-NAME-042|tmm2|def|0|
LOG BNC|BIGIP-NAME-042|tmm2|inns|0|p
LOG BNC|BIGIP-NAME-042|tmm2|notproc|1|"::bnq42::none" isn't a procedure
LOG BNC|BIGIP-NAME-042|tmm2|procs|0|::bnq42::p
LOG BNC|BIGIP-NAME-042|tmm3|args|0|a b args
LOG BNC|BIGIP-NAME-042|tmm3|bare|0|bnq42g ::bnq42g
LOG BNC|BIGIP-NAME-042|tmm3|body|0|return body
LOG BNC|BIGIP-NAME-042|tmm3|deflt|0|1 2
LOG BNC|BIGIP-NAME-042|tmm3|def|0|
LOG BNC|BIGIP-NAME-042|tmm3|inns|0|p
LOG BNC|BIGIP-NAME-042|tmm3|notproc|1|"::bnq42::none" isn't a procedure
LOG BNC|BIGIP-NAME-042|tmm3|procs|0|::bnq42::p
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
