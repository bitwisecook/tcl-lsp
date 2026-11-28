# BIGIP-NAME-033: `info exists`, `info vars`, `info globals` with qualified names and patterns (tmsh `cli script`)

## Question

Which spellings do the variable inventory commands accept and return?

Drives `NativeNameProtocol::namespace_variable_query_input` (`rust/tcl-syntax/src/naming/native.rs`) and `original_namespace_variable_snapshot_support` (`rust/tcl-syntax/src/naming/script_namespace_snapshot.rs`).

Filed under [bigip-name-033](../bigip/questions/bigip-name-033.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c33 {
proc script::run {} {
    set bnc_id BIGIP-NAME-033
    set bnc_obs {
        def     {namespace eval ::bnq33 {variable bnq33a 1; variable bnq33arr; set bnq33arr(k) 1}; set ::bnq33g 1; list}
        exists  {list [info exists ::bnq33::bnq33a] [info exists bnq33::bnq33a] [info exists ::bnq33::bnq33arr(k)] [info exists ::bnq33::bnq33arr(z)] [info exists ::bnq33::none] [info exists ::bnq33none::x]}
        vars    {lsort [info vars ::bnq33::*]}
        relv    {lsort [info vars bnq33::*]}
        glob    {list [info vars bnq33g] [info vars ::bnq33g]}
        inns    {namespace eval ::bnq33 {lsort [info vars bnq33*]}}
        globals {list [info globals bnq33g] [info globals ::bnq33g] [info globals :bnq33g]}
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
OUT BNC|BIGIP-NAME-033|cli|def|0|
OUT BNC|BIGIP-NAME-033|cli|exists|0|1 1 1 0 0 0
OUT BNC|BIGIP-NAME-033|cli|vars|0|::bnq33::bnq33a ::bnq33::bnq33arr
OUT BNC|BIGIP-NAME-033|cli|relv|0|::bnq33::bnq33a ::bnq33::bnq33arr
OUT BNC|BIGIP-NAME-033|cli|glob|0|bnq33g ::bnq33g
OUT BNC|BIGIP-NAME-033|cli|inns|0|bnq33a bnq33arr bnq33g
OUT BNC|BIGIP-NAME-033|cli|globals|0|bnq33g {} {}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
