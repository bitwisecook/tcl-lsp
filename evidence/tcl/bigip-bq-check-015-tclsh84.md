# BIGIP-NAME-015: Command heads that are braced, substituted, computed or list-built (on-box `tclsh8.4`)

## Question

Does a command name with a space or assembled at run time reach the same command as its literal spelling, and does string interpolation split it?

Selects `native_command_source_word` (`rust/tcl-syntax/src/naming/native.rs`) and `word_is_dynamic` (`rust/tcl-syntax/src/naming.rs`): the name is the whole first word after substitution.

Filed under [bigip-name-015](../bigip/questions/bigip-name-015.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-015
set bnc_obs {
        def    {namespace eval ::bnq15 {}; proc {::bnq15::two words} {x} {return $x}; proc ::bnq15::h {} {return H}; list}
        braced {{::bnq15::two words} A}
        subst  {set h {::bnq15::two words}; $h B}
        comp   {set n ::bnq15; ${n}::h}
        strng  {set h {::bnq15::two words}; eval "$h C"}
        listp  {set p [list {::bnq15::two words} D]; eval $p}
}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    puts "BNC|$bnc_id|tclsh|$bnc_l|$bnc_rc|$bnc_r"
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, on-box `tclsh8.4`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: process standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
RUN rc=0
OUT BNC|BIGIP-NAME-015|tclsh|def|0|
OUT BNC|BIGIP-NAME-015|tclsh|braced|0|A
OUT BNC|BIGIP-NAME-015|tclsh|subst|0|B
OUT BNC|BIGIP-NAME-015|tclsh|comp|0|H
OUT BNC|BIGIP-NAME-015|tclsh|strng|1|invalid command name "::bnq15::two"
OUT BNC|BIGIP-NAME-015|tclsh|listp|0|D
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
