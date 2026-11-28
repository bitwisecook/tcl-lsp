# BIGIP-NAME-021: Deleting and recreating a namespace (tmsh `cli script`)

## Question

Do the namespace's commands and variables disappear on `namespace delete`, and does a recreated namespace start empty?

Selects `NativeNameProtocol::namespace_command_teardown` and the `Operation::Delete` branch of `report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-021](../bigip/questions/bigip-name-021.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c21 {
proc script::run {} {
    set bnc_id BIGIP-NAME-021
    set bnc_obs {
        def     {namespace eval ::bnq21 {variable v OLD}; proc ::bnq21::p {} {return OLD}; list}
        del     {namespace delete ::bnq21; list [namespace exists ::bnq21] [namespace which -command ::bnq21::p] [info exists ::bnq21::v]}
        gone    {::bnq21::p}
        again   {namespace eval ::bnq21 {variable v NEW}; proc ::bnq21::p {} {return NEW}; list [::bnq21::p] [set ::bnq21::v]}
        delmiss {namespace delete ::bnq21none}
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
OUT BNC|BIGIP-NAME-021|cli|def|0|
OUT BNC|BIGIP-NAME-021|cli|del|0|0 {} 0
OUT BNC|BIGIP-NAME-021|cli|gone|1|invalid command name "::bnq21::p"
OUT BNC|BIGIP-NAME-021|cli|again|0|NEW NEW
OUT BNC|BIGIP-NAME-021|cli|delmiss|1|unknown namespace "::bnq21none" in namespace delete command
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
