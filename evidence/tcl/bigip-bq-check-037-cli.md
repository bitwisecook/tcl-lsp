# BIGIP-NAME-037: Which characters end an unbraced `$name` (tmsh `cli script`)

## Question

Does an unbraced name consist of ASCII letters, digits, underscore and runs of two or more colons, with a single colon ending it?

`VarSyntax::Tcl` (`rust/tcl-dialect/src/grammar.rs`) and `is_bare_var_name` (`rust/tcl-syntax/src/naming.rs`).

Filed under [bigip-name-037](../bigip/questions/bigip-name-037.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c37 {
proc script::run {} {
    set bnc_id BIGIP-NAME-037
    set bnc_obs {
        def    {set bnq37 V; set bnq37_x U; namespace eval ::bnq37n {variable v NV; variable w NW}; list}
        under  {set r "$bnq37_x,$bnq37-x,$bnq37.x"}
        colon1 {set r "$bnq37:b"}
        colon2 {set r "$bnq37n::v"}
        colon3 {set r "$bnq37n:::v"}
        trail  {set r "$bnq37n::"}
        lead   {set r "$::bnq37,${::bnq37}"}
        chain  {set r "$::bnq37n::v$::bnq37n::w"}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, tmsh `cli script`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh run cli script`, standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
RUN rc=0
OUT BNC|BIGIP-NAME-037|cli|def|0|
OUT BNC|BIGIP-NAME-037|cli|under|0|U,V-x,V.x
OUT BNC|BIGIP-NAME-037|cli|colon1|0|V:b
OUT BNC|BIGIP-NAME-037|cli|colon2|0|NV
OUT BNC|BIGIP-NAME-037|cli|colon3|0|NV
OUT BNC|BIGIP-NAME-037|cli|trail|1|can't read "bnq37n::": no such variable
OUT BNC|BIGIP-NAME-037|cli|lead|0|V,V
OUT BNC|BIGIP-NAME-037|cli|chain|0|NVNW
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
