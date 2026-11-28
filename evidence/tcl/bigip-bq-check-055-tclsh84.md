# BIGIP-NAME-055: `rename` of a protocol command (lab only) (on-box `tclsh8.4`)

## Question

Can a built-in iRules command be renamed, and does the old name stop resolving?

If built-ins can be renamed at run time, a `rename` in rule text invalidates the registry's static binding for that name on that TMM; the analyser needs to know whether to honour or refuse such renames.

Filed under [owner-destructive-rename](../bigip/questions/owner-destructive-rename.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-055
set bnc_obs {
        ren {set c [catch {rename ::IP::tos ::bnc_keep55} m]; set w [list [namespace which -command ::IP::tos] [namespace which -command ::bnc_keep55]]; set b [catch {rename ::bnc_keep55 ::IP::tos} m2]; list $c $m $w $b $m2 [namespace which -command ::IP::tos]}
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
OUT BNC|BIGIP-NAME-055|tclsh|ren|0|1 {can't rename "::IP::tos": command doesn't exist} {{} {}} 1 {can't rename "::bnc_keep55": command doesn't exist} {}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
