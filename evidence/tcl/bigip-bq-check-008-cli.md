# BIGIP-NAME-008: `namespace which -command` (tmsh `cli script`)

## Question

What does `namespace which` return for relative, fallback, absolute, missing and built-in names?

Drives `original_script_name_query_support` (`rust/tcl-syntax/src/naming/script_name_query.rs`) and every consumer that turns a written name into a fully qualified one.

Filed under [bigip-name-008](../bigip/questions/bigip-name-008.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c8 {
proc script::run {} {
    set bnc_id BIGIP-NAME-008
    set bnc_obs {
        def     {namespace eval ::bnq8 {}; proc ::bnq8::p {} {}; proc ::bnq8g {} {}; list}
        rel     {namespace eval ::bnq8 {namespace which -command p}}
        fall    {namespace eval ::bnq8 {namespace which -command bnq8g}}
        abs     {namespace which -command ::bnq8::p}
        miss    {namespace which -command ::bnq8::none}
        builtin {namespace eval ::bnq8 {namespace which -command set}}
        noflag  {namespace which bnq8g}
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
OUT BNC|BIGIP-NAME-008|cli|def|0|
OUT BNC|BIGIP-NAME-008|cli|rel|0|::bnq8::p
OUT BNC|BIGIP-NAME-008|cli|fall|0|::bnq8g
OUT BNC|BIGIP-NAME-008|cli|abs|0|::bnq8::p
OUT BNC|BIGIP-NAME-008|cli|miss|0|
OUT BNC|BIGIP-NAME-008|cli|builtin|0|::set
OUT BNC|BIGIP-NAME-008|cli|noflag|0|::bnq8g
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
