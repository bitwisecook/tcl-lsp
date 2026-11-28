# BIGIP-NAME-039: Non-ASCII bytes after an unbraced `$name` (on-box `tclsh8.4`)

## Question

Does the unbraced scanner stop before a byte above 0x7f?

`VarSyntax::name_allows_high_bytes` is false for every Tcl-family grammar including `GRAMMAR_F5_TCL`, so the lexer stops; the tmsh-hosted contexts were measured consuming Latin-1 letters, which no grammar value models.

Filed under [bigip-name-039](../bigip/questions/bigip-name-039.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-039
set bnc_obs {
        def  {set bnq39 SHORT; set n bnq39[binary format H* e9]; set $n FULL; list}
        unbr {set n bnq39[binary format H* e9]; set c [catch {subst "\$$n"} m]; binary scan $m H* h; list $c $h}
        brcd {set n bnq39[binary format H* e9]; set c [catch {subst "\${$n}"} m]; binary scan $m H* h; list $c $h}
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
OUT BNC|BIGIP-NAME-039|tclsh|def|0|
OUT BNC|BIGIP-NAME-039|tclsh|unbr|0|0 46554c4c
OUT BNC|BIGIP-NAME-039|tclsh|brcd|0|0 46554c4c
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
