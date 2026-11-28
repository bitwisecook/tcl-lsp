# BIGIP-NAME-015: Command heads that are braced, substituted, computed or list-built (TMM `RULE_INIT`)

## Question

Does a command name with a space or assembled at run time reach the same command as its literal spelling, and does string interpolation split it?

Selects `native_command_source_word` (`rust/tcl-syntax/src/naming/native.rs`) and `word_is_dynamic` (`rust/tcl-syntax/src/naming.rs`): the name is the whole first word after substitution.

Filed under [bigip-name-015](../bigip/questions/bigip-name-015.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r15 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-015
    set bnc_obs {
        def    {namespace eval ::bnq15 {}; proc {::bnq15::two words} {x} {return $x}; proc ::bnq15::h {} {return H}; list}
        braced {{::bnq15::two words} A}
        subst  {set h {::bnq15::two words}; $h B}
        comp   {set n ::bnq15; ${n}::h}
        strng  {set h {::bnq15::two words}; eval "$h C"}
        listp  {set p [list {::bnq15::two words} D]; eval $p}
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
LOG BNC|BIGIP-NAME-015|tmm0|braced|0|A
LOG BNC|BIGIP-NAME-015|tmm0|comp|0|H
LOG BNC|BIGIP-NAME-015|tmm0|def|0|
LOG BNC|BIGIP-NAME-015|tmm0|listp|0|D
LOG BNC|BIGIP-NAME-015|tmm0|strng|1|invalid command name "::bnq15::two"
LOG BNC|BIGIP-NAME-015|tmm0|subst|0|B
LOG BNC|BIGIP-NAME-015|tmm1|braced|0|A
LOG BNC|BIGIP-NAME-015|tmm1|comp|0|H
LOG BNC|BIGIP-NAME-015|tmm1|def|0|
LOG BNC|BIGIP-NAME-015|tmm1|listp|0|D
LOG BNC|BIGIP-NAME-015|tmm1|strng|1|invalid command name "::bnq15::two"
LOG BNC|BIGIP-NAME-015|tmm1|subst|0|B
LOG BNC|BIGIP-NAME-015|tmm2|braced|0|A
LOG BNC|BIGIP-NAME-015|tmm2|comp|0|H
LOG BNC|BIGIP-NAME-015|tmm2|def|0|
LOG BNC|BIGIP-NAME-015|tmm2|listp|0|D
LOG BNC|BIGIP-NAME-015|tmm2|strng|1|invalid command name "::bnq15::two"
LOG BNC|BIGIP-NAME-015|tmm2|subst|0|B
LOG BNC|BIGIP-NAME-015|tmm3|braced|0|A
LOG BNC|BIGIP-NAME-015|tmm3|comp|0|H
LOG BNC|BIGIP-NAME-015|tmm3|def|0|
LOG BNC|BIGIP-NAME-015|tmm3|listp|0|D
LOG BNC|BIGIP-NAME-015|tmm3|strng|1|invalid command name "::bnq15::two"
LOG BNC|BIGIP-NAME-015|tmm3|subst|0|B
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
