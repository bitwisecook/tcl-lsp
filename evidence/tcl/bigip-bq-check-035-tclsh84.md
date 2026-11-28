# BIGIP-NAME-035: `${name}` and `${name(index)}` (on-box `tclsh8.4`)

## Question

Does a braced reference end at the first `}`, accept any characters, and treat a trailing `(index)` as an array element?

`GRAMMAR_F5_TCL` inherits `braced_var: BracedVarStyle::FirstClose` (`rust/tcl-dialect/src/grammar.rs`); `split_array_name_braced_for_style` (`rust/tcl-syntax/src/naming.rs`) splits the element.

Filed under [bigip-name-035](../bigip/questions/bigip-name-035.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-035
set bnc_obs {
        def   {set bnq35a(k) ELEM; set {bnq35 b} SPACE; set bnq35d\x7bx FIRST; set bnq35e ESC; list}
        elem  {set r ${bnq35a(k)}}
        space {set r ${bnq35 b}}
        close {set r ${bnq35d{x}y}}
        adj   {set r ${bnq35e}tail}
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
OUT BNC|BIGIP-NAME-035|tclsh|def|0|
OUT BNC|BIGIP-NAME-035|tclsh|elem|0|ELEM
OUT BNC|BIGIP-NAME-035|tclsh|space|0|SPACE
OUT BNC|BIGIP-NAME-035|tclsh|close|0|FIRSTy}
OUT BNC|BIGIP-NAME-035|tclsh|adj|0|ESCtail
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
