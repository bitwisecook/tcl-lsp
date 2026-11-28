# BIGIP-NAME-023: `namespace code` and `namespace inscope` (tmsh `cli script`)

## Question

Does `namespace code` capture the defining namespace, and how does `namespace inscope` pass extra arguments and report a missing namespace?

Callback prefixes are resolved by the analyser from the captured namespace; the missing-namespace wording is the `Operation::Inscope` branch of `report_native_namespace_operation_error`.

Filed under [bigip-name-023](../bigip/questions/bigip-name-023.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c23 {
proc script::run {} {
    set bnc_id BIGIP-NAME-023
    set bnc_obs {
        def  {namespace eval ::bnq23 {}; proc ::bnq23::bnq23p {a} {return [list NS $a]}; proc ::bnq23p {a} {return [list GLOBAL $a]}; list}
        code {namespace eval ::bnq23 {namespace code {bnq23p X}}}
        run  {eval [namespace eval ::bnq23 {namespace code {bnq23p X}}]}
        insc {namespace inscope ::bnq23 bnq23p {Y Z}}
        miss {namespace inscope ::bnq23none {set x}}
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
OUT BNC|BIGIP-NAME-023|cli|def|0|
OUT BNC|BIGIP-NAME-023|cli|code|0|::namespace inscope ::bnq23 {bnq23p X}
OUT BNC|BIGIP-NAME-023|cli|run|0|NS X
OUT BNC|BIGIP-NAME-023|cli|insc|0|NS {Y Z}
OUT BNC|BIGIP-NAME-023|cli|miss|1|unknown namespace "::bnq23none" in inscope namespace command
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
