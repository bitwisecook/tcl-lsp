# BIGIP-NAME-034: `$name(index)`: where the index ends and what it may contain (TMM `RULE_INIT`)

## Question

In a `$name(index)` substitution, is the index everything up to the first `)`, with variable and command substitution inside it and spaces allowed?

`GRAMMAR_F5_TCL` (`rust/tcl-dialect/src/model/family.rs`) inherits `array_index: ArrayIndexSyntax::Tcl8` and `var_syntax: VarSyntax::Tcl` from the 8.4 grammar (`rust/tcl-dialect/src/grammar.rs`); the scanner is `scan_var_ref` (`rust/tcl-lexer/src/word_parts.rs`).

Filed under [bigip-name-034](../bigip/questions/bigip-name-034.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r34 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-034
    set bnc_obs {
        def   {array set bnq34 {k K {x(y} XY {a b} AB p::q PQ {} EMPTY}; set bnq34i k; list}
        plain {set r $bnq34(k)}
        var   {set r $bnq34($bnq34i)}
        cmd   {set r $bnq34([string tolower K])}
        space {set r $bnq34(a b)}
        nest  {set r $bnq34(x(y))}
        empty {set r $bnq34()}
        colon {set r $bnq34(p::q)}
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
LOG BNC|BIGIP-NAME-034|tmm0|cmd|0|K
LOG BNC|BIGIP-NAME-034|tmm0|colon|0|PQ
LOG BNC|BIGIP-NAME-034|tmm0|def|0|
LOG BNC|BIGIP-NAME-034|tmm0|empty|0|EMPTY
LOG BNC|BIGIP-NAME-034|tmm0|nest|0|XY)
LOG BNC|BIGIP-NAME-034|tmm0|plain|0|K
LOG BNC|BIGIP-NAME-034|tmm0|space|0|AB
LOG BNC|BIGIP-NAME-034|tmm0|var|0|K
LOG BNC|BIGIP-NAME-034|tmm1|cmd|0|K
LOG BNC|BIGIP-NAME-034|tmm1|colon|0|PQ
LOG BNC|BIGIP-NAME-034|tmm1|def|0|
LOG BNC|BIGIP-NAME-034|tmm1|empty|0|EMPTY
LOG BNC|BIGIP-NAME-034|tmm1|nest|0|XY)
LOG BNC|BIGIP-NAME-034|tmm1|plain|0|K
LOG BNC|BIGIP-NAME-034|tmm1|space|0|AB
LOG BNC|BIGIP-NAME-034|tmm1|var|0|K
LOG BNC|BIGIP-NAME-034|tmm2|cmd|0|K
LOG BNC|BIGIP-NAME-034|tmm2|colon|0|PQ
LOG BNC|BIGIP-NAME-034|tmm2|def|0|
LOG BNC|BIGIP-NAME-034|tmm2|empty|0|EMPTY
LOG BNC|BIGIP-NAME-034|tmm2|nest|0|XY)
LOG BNC|BIGIP-NAME-034|tmm2|plain|0|K
LOG BNC|BIGIP-NAME-034|tmm2|space|0|AB
LOG BNC|BIGIP-NAME-034|tmm2|var|0|K
LOG BNC|BIGIP-NAME-034|tmm3|cmd|0|K
LOG BNC|BIGIP-NAME-034|tmm3|colon|0|PQ
LOG BNC|BIGIP-NAME-034|tmm3|def|0|
LOG BNC|BIGIP-NAME-034|tmm3|empty|0|EMPTY
LOG BNC|BIGIP-NAME-034|tmm3|nest|0|XY)
LOG BNC|BIGIP-NAME-034|tmm3|plain|0|K
LOG BNC|BIGIP-NAME-034|tmm3|space|0|AB
LOG BNC|BIGIP-NAME-034|tmm3|var|0|K
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
