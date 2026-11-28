# BIGIP-NAME-044: Formal parameter names that are qualified or look like array elements (TMM `RULE_INIT`)

## Question

Which formal parameter names does `proc` refuse, and with which message?

`FormalParameterError::message_for_definition_bytes` (`rust/tcl-syntax/src/formal_params.rs`) has an 8.4-only wording that includes the procedure name; `vendor_source_formal_extents` (`rust/tcl-syntax/src/naming/vendor_source.rs`) reads F5 formal lists with the Tcl grammar.

Filed under [bigip-name-044](../bigip/questions/bigip-name-044.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r44 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-044
    set bnc_obs {
        qualf  {proc ::bnq44a {x::y} {}}
        arrf   {proc ::bnq44b {x(y)} {}}
        emptyf {proc ::bnq44c {{}} {}}
        colonf {proc ::bnq44d {x:y} {return ${x:y}}; ::bnq44d V}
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
LOG BNC|BIGIP-NAME-044|tmm0|arrf|1|procedure "bnq44b" has formal parameter "x(y)" that is an array element
LOG BNC|BIGIP-NAME-044|tmm0|colonf|0|V
LOG BNC|BIGIP-NAME-044|tmm0|emptyf|1|procedure "bnq44c" has argument with no name
LOG BNC|BIGIP-NAME-044|tmm0|qualf|1|procedure "bnq44a" has formal parameter "x::y" that is not a simple name
LOG BNC|BIGIP-NAME-044|tmm1|arrf|1|procedure "bnq44b" has formal parameter "x(y)" that is an array element
LOG BNC|BIGIP-NAME-044|tmm1|colonf|0|V
LOG BNC|BIGIP-NAME-044|tmm1|emptyf|1|procedure "bnq44c" has argument with no name
LOG BNC|BIGIP-NAME-044|tmm1|qualf|1|procedure "bnq44a" has formal parameter "x::y" that is not a simple name
LOG BNC|BIGIP-NAME-044|tmm2|arrf|1|procedure "bnq44b" has formal parameter "x(y)" that is an array element
LOG BNC|BIGIP-NAME-044|tmm2|colonf|0|V
LOG BNC|BIGIP-NAME-044|tmm2|emptyf|1|procedure "bnq44c" has argument with no name
LOG BNC|BIGIP-NAME-044|tmm2|qualf|1|procedure "bnq44a" has formal parameter "x::y" that is not a simple name
LOG BNC|BIGIP-NAME-044|tmm3|arrf|1|procedure "bnq44b" has formal parameter "x(y)" that is an array element
LOG BNC|BIGIP-NAME-044|tmm3|colonf|0|V
LOG BNC|BIGIP-NAME-044|tmm3|emptyf|1|procedure "bnq44c" has argument with no name
LOG BNC|BIGIP-NAME-044|tmm3|qualf|1|procedure "bnq44a" has formal parameter "x::y" that is not a simple name
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
