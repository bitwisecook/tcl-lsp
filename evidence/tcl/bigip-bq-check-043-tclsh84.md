# BIGIP-NAME-043: `proc` defined inside a proc; redefinition (on-box `tclsh8.4`)

## Question

Is a relative `proc` name defined while a proc body runs created in that proc's namespace, and does redefinition replace the command?

Same publication rule as BIGIP-NAME-041, reached from a call frame instead of `namespace eval`.

Filed under [bigip-name-043](../bigip/questions/bigip-name-043.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-043
set bnc_obs {
        inner    {proc ::bnq43o {} {proc ::bnq43i {} {return IN}; ::bnq43i}; ::bnq43o}
        innerrel {namespace eval ::bnq43 {}; proc ::bnq43::o {} {proc bnq43d {} {return [namespace current]}; bnq43d}; list [::bnq43::o] [namespace which -command ::bnq43::bnq43d] [namespace which -command ::bnq43d]}
        redef    {proc ::bnq43r {} {return one}; proc ::bnq43r {} {return two}; ::bnq43r}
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
OUT BNC|BIGIP-NAME-043|tclsh|inner|0|IN
OUT BNC|BIGIP-NAME-043|tclsh|innerrel|0|::bnq43 ::bnq43::bnq43d {}
OUT BNC|BIGIP-NAME-043|tclsh|redef|0|two
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
