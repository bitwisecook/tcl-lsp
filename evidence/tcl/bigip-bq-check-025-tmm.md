# BIGIP-NAME-025: Qualified variable names: read, write, missing parent (TMM `RULE_INIT`)

## Question

Do `::ns::v`, `ns::v` and colon-run spellings address the namespace variable, and what are the missing-variable and missing-namespace messages?

Selects `NativeNameProtocol::variable_root_input` and `report_native_variable_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`) and `is_qualified` (`rust/tcl-syntax/src/naming.rs`).

Filed under [bigip-name-025](../bigip/questions/bigip-name-025.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r25 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-025
    set bnc_obs {
        def    {namespace eval ::bnq25 {variable v NSVAL}; set ::bnq25g GVAL; list}
        abs    {set ::bnq25::v}
        rel    {set bnq25::v}
        dollar {list $::bnq25::v $bnq25::v ${::bnq25::v} $::bnq25g}
        wr     {set ::bnq25::w 5; set bnq25::w}
        nopar  {set ::bnq25none::x 1}
        rdmiss {set ::bnq25::none}
        triple {set ::bnq25:::v}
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
LOG BNC|BIGIP-NAME-025|tmm0|abs|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm0|def|0|
LOG BNC|BIGIP-NAME-025|tmm0|dollar|0|NSVAL NSVAL NSVAL GVAL
LOG BNC|BIGIP-NAME-025|tmm0|nopar|1|can't set "::bnq25none::x": parent namespace doesn't exist
LOG BNC|BIGIP-NAME-025|tmm0|rdmiss|1|can't read "::bnq25::none": no such variable
LOG BNC|BIGIP-NAME-025|tmm0|rel|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm0|triple|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm0|wr|0|5
LOG BNC|BIGIP-NAME-025|tmm1|abs|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm1|def|0|
LOG BNC|BIGIP-NAME-025|tmm1|dollar|0|NSVAL NSVAL NSVAL GVAL
LOG BNC|BIGIP-NAME-025|tmm1|nopar|1|can't set "::bnq25none::x": parent namespace doesn't exist
LOG BNC|BIGIP-NAME-025|tmm1|rdmiss|1|can't read "::bnq25::none": no such variable
LOG BNC|BIGIP-NAME-025|tmm1|rel|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm1|triple|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm1|wr|0|5
LOG BNC|BIGIP-NAME-025|tmm2|abs|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm2|def|0|
LOG BNC|BIGIP-NAME-025|tmm2|dollar|0|NSVAL NSVAL NSVAL GVAL
LOG BNC|BIGIP-NAME-025|tmm2|nopar|1|can't set "::bnq25none::x": parent namespace doesn't exist
LOG BNC|BIGIP-NAME-025|tmm2|rdmiss|1|can't read "::bnq25::none": no such variable
LOG BNC|BIGIP-NAME-025|tmm2|rel|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm2|triple|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm2|wr|0|5
LOG BNC|BIGIP-NAME-025|tmm3|abs|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm3|def|0|
LOG BNC|BIGIP-NAME-025|tmm3|dollar|0|NSVAL NSVAL NSVAL GVAL
LOG BNC|BIGIP-NAME-025|tmm3|nopar|1|can't set "::bnq25none::x": parent namespace doesn't exist
LOG BNC|BIGIP-NAME-025|tmm3|rdmiss|1|can't read "::bnq25::none": no such variable
LOG BNC|BIGIP-NAME-025|tmm3|rel|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm3|triple|0|NSVAL
LOG BNC|BIGIP-NAME-025|tmm3|wr|0|5
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
