# BIGIP-NAME-009: `namespace origin` (on-box `tclsh8.4`)

## Question

Does `namespace origin` follow an import to its source, return a plain command's own name, and fail with `invalid command name` for a missing one?

Import chains and origin reports are modelled from the import rows of `namespace_op_vectors.txt`; consumers use them to navigate from an imported name to its definition.

Filed under [bigip-name-009](../bigip/questions/bigip-name-009.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-009
set bnc_obs {
        def   {namespace eval ::bnq9a {namespace export p}; proc ::bnq9a::p {} {return A}; namespace eval ::bnq9b {namespace import ::bnq9a::p}; list}
        imp   {namespace origin ::bnq9b::p}
        plain {namespace origin ::bnq9a::p}
        built {namespace origin set}
        miss  {namespace origin ::bnq9b::none}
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
OUT BNC|BIGIP-NAME-009|tclsh|def|0|
OUT BNC|BIGIP-NAME-009|tclsh|imp|0|::bnq9a::p
OUT BNC|BIGIP-NAME-009|tclsh|plain|0|::bnq9a::p
OUT BNC|BIGIP-NAME-009|tclsh|built|0|::set
OUT BNC|BIGIP-NAME-009|tclsh|miss|1|invalid command name "::bnq9b::none"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
