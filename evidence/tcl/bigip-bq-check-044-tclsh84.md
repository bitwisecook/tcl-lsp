# BIGIP-NAME-044: Formal parameter names that are qualified or look like array elements (on-box `tclsh8.4`)

## Question

Which formal parameter names does `proc` refuse, and with which message?

`FormalParameterError::message_for_definition_bytes` (`rust/tcl-syntax/src/formal_params.rs`) has an 8.4-only wording that includes the procedure name; `vendor_source_formal_extents` (`rust/tcl-syntax/src/naming/vendor_source.rs`) reads F5 formal lists with the Tcl grammar.

Filed under [bigip-name-044](../bigip/questions/bigip-name-044.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-044
set bnc_obs {
        qualf  {proc ::bnq44a {x::y} {}}
        arrf   {proc ::bnq44b {x(y)} {}}
        emptyf {proc ::bnq44c {{}} {}}
        colonf {proc ::bnq44d {x:y} {return ${x:y}}; ::bnq44d V}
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
OUT BNC|BIGIP-NAME-044|tclsh|qualf|1|procedure "bnq44a" has formal parameter "x::y" that is not a simple name
OUT BNC|BIGIP-NAME-044|tclsh|arrf|1|procedure "bnq44b" has formal parameter "x(y)" that is an array element
OUT BNC|BIGIP-NAME-044|tclsh|emptyf|1|procedure "bnq44c" has argument with no name
OUT BNC|BIGIP-NAME-044|tclsh|colonf|0|V
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
