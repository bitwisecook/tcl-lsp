# BIGIP-NAME-036: Qualified names followed by `(` (TMM `RULE_INIT`)

## Question

Does `$ns::arr(k)` read an element of a namespace array, and does `$ns::(k)` read the array whose simple name is empty?

Selects `variable_reference_root_bytes` (`rust/tcl-syntax/src/naming.rs`) and `scan_var_ref`: the name part includes the `::` runs, the index starts at `(`.

Filed under [bigip-name-036](../bigip/questions/bigip-name-036.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r36 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-036
    set bnc_obs {
        def    {namespace eval ::bnq36 {variable arr; set arr(k) NSARR; variable {}; set (e) EMPTYNAME}; set bnq36i k; list}
        qual   {set r $::bnq36::arr(k)}
        rel    {set r $bnq36::arr(k)}
        idx    {set r $::bnq36::arr($bnq36i)}
        braced {set r ${::bnq36::arr(k)}}
        etail  {set r $::bnq36::(e)}
        clean  {catch {unset {}}; list}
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
LOG BNC|BIGIP-NAME-036|tmm0|braced|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm0|clean|0|
LOG BNC|BIGIP-NAME-036|tmm0|def|0|
LOG BNC|BIGIP-NAME-036|tmm0|etail|0|EMPTYNAME
LOG BNC|BIGIP-NAME-036|tmm0|idx|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm0|qual|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm0|rel|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm1|braced|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm1|clean|0|
LOG BNC|BIGIP-NAME-036|tmm1|def|0|
LOG BNC|BIGIP-NAME-036|tmm1|etail|0|EMPTYNAME
LOG BNC|BIGIP-NAME-036|tmm1|idx|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm1|qual|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm1|rel|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm2|braced|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm2|clean|0|
LOG BNC|BIGIP-NAME-036|tmm2|def|0|
LOG BNC|BIGIP-NAME-036|tmm2|etail|0|EMPTYNAME
LOG BNC|BIGIP-NAME-036|tmm2|idx|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm2|qual|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm2|rel|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm3|braced|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm3|clean|0|
LOG BNC|BIGIP-NAME-036|tmm3|def|0|
LOG BNC|BIGIP-NAME-036|tmm3|etail|0|EMPTYNAME
LOG BNC|BIGIP-NAME-036|tmm3|idx|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm3|qual|0|NSARR
LOG BNC|BIGIP-NAME-036|tmm3|rel|0|NSARR
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
