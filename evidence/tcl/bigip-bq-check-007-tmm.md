# BIGIP-NAME-007: Single colons are ordinary name characters; leading `:` in a namespace (TMM `RULE_INIT`)

## Question

Is a lone `:` an ordinary character in a command name, and is a `proc` whose name starts with `:` refused inside a non-global namespace?

The lone-colon rows of `command_resolution_vectors.txt` carry `8.4-8.5=!ERROR` for a leading-colon proc in a non-global namespace; F5 is assumed to take the 8.4 column. Publication goes through `NativeNameProtocol::command_publication_input` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-007](../bigip/questions/bigip-name-007.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r7 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-007
    set bnc_obs {
        def   {namespace eval ::bnq7 {}; proc ::bnq7::a:b {} {return MID}; proc ::bnq7::c: {} {return END}; proc ::bnq7:g {} {return GLOBALCOLON}; list}
        mid   {::bnq7::a:b}
        end   {::bnq7::c:}
        glob  {bnq7:g}
        which {namespace eval ::bnq7 {namespace which -command c:}}
        lead  {set c [catch {namespace eval ::bnq7 {proc :bnq7l {} {return LEAD}}} m]; catch {rename :bnq7l {}}; list $c $m}
        leadg {proc :bnq7g {} {return LEADG}; set r [:bnq7g]; rename :bnq7g {}; set r}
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
LOG BNC|BIGIP-NAME-007|tmm0|def|0|
LOG BNC|BIGIP-NAME-007|tmm0|end|0|END
LOG BNC|BIGIP-NAME-007|tmm0|glob|0|GLOBALCOLON
LOG BNC|BIGIP-NAME-007|tmm0|leadg|0|LEADG
LOG BNC|BIGIP-NAME-007|tmm0|lead|0|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}
LOG BNC|BIGIP-NAME-007|tmm0|mid|0|MID
LOG BNC|BIGIP-NAME-007|tmm0|which|0|::bnq7::c:
LOG BNC|BIGIP-NAME-007|tmm1|def|0|
LOG BNC|BIGIP-NAME-007|tmm1|end|0|END
LOG BNC|BIGIP-NAME-007|tmm1|glob|0|GLOBALCOLON
LOG BNC|BIGIP-NAME-007|tmm1|leadg|0|LEADG
LOG BNC|BIGIP-NAME-007|tmm1|lead|0|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}
LOG BNC|BIGIP-NAME-007|tmm1|mid|0|MID
LOG BNC|BIGIP-NAME-007|tmm1|which|0|::bnq7::c:
LOG BNC|BIGIP-NAME-007|tmm2|def|0|
LOG BNC|BIGIP-NAME-007|tmm2|end|0|END
LOG BNC|BIGIP-NAME-007|tmm2|glob|0|GLOBALCOLON
LOG BNC|BIGIP-NAME-007|tmm2|leadg|0|LEADG
LOG BNC|BIGIP-NAME-007|tmm2|lead|0|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}
LOG BNC|BIGIP-NAME-007|tmm2|mid|0|MID
LOG BNC|BIGIP-NAME-007|tmm2|which|0|::bnq7::c:
LOG BNC|BIGIP-NAME-007|tmm3|def|0|
LOG BNC|BIGIP-NAME-007|tmm3|end|0|END
LOG BNC|BIGIP-NAME-007|tmm3|glob|0|GLOBALCOLON
LOG BNC|BIGIP-NAME-007|tmm3|leadg|0|LEADG
LOG BNC|BIGIP-NAME-007|tmm3|lead|0|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}
LOG BNC|BIGIP-NAME-007|tmm3|mid|0|MID
LOG BNC|BIGIP-NAME-007|tmm3|which|0|::bnq7::c:
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
