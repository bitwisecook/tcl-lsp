# BIGIP-NAME-027: The `variable` command (tmsh `cli script`)

## Question

How does `variable` treat alternating name/value arguments, a trailing name without a value, qualified names and array-element names?

Declarations feed `NativeCompiledVariableRecipe` (`rust/tcl-syntax/src/naming/compiled_variables.rs`), which has 8.4-specific handling of declared names.

Filed under [bigip-name-027](../bigip/questions/bigip-name-027.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c27 {
proc script::run {} {
    set bnc_id BIGIP-NAME-027
    set bnc_obs {
        decl   {namespace eval ::bnq27 {variable a 1 b 2 c}; list [set ::bnq27::a] [set ::bnq27::b] [info exists ::bnq27::c] [namespace which -variable ::bnq27::c]}
        inproc {proc ::bnq27::p {} {variable a; incr a; return $a}; ::bnq27::p}
        qual   {proc ::bnq27q {} {variable ::bnq27::b; return $b}; ::bnq27q}
        undef  {proc ::bnq27::r {} {variable c; info exists c}; ::bnq27::r}
        alt    {namespace eval ::bnq27 {variable x y; list $x [info exists y]}}
        arr    {namespace eval ::bnq27 {variable e(k) 1}}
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
OUT BNC|BIGIP-NAME-027|cli|decl|0|1 2 0 ::bnq27::c
OUT BNC|BIGIP-NAME-027|cli|inproc|0|2
OUT BNC|BIGIP-NAME-027|cli|qual|0|2
OUT BNC|BIGIP-NAME-027|cli|undef|0|0
OUT BNC|BIGIP-NAME-027|cli|alt|0|y 0
OUT BNC|BIGIP-NAME-027|cli|arr|1|can't define "e(k)": name refers to an element in an array
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
