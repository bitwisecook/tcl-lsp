# BIGIP-NAME-005: Runs of colons inside command names (on-box `tclsh8.4`)

## Question

Does a run of two or more colons act as one separator wherever it appears in a command name?

Selects `written_separator_extent`, `written_command_parts` and `canonical_written_command` (`rust/tcl-syntax/src/naming.rs`), which collapse a written run to one separator.

Filed under [bigip-name-005](../bigip/questions/bigip-name-005.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-005
set bnc_obs {
        def    {namespace eval ::bnq5 {}; proc ::bnq5::p {} {return P}; list}
        triple {::bnq5:::p}
        many   {:::::bnq5::::p}
        relrun {bnq5:::p}
        innsev {namespace eval ::bnq5 {:::bnq5:::p}}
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
OUT BNC|BIGIP-NAME-005|tclsh|def|0|
OUT BNC|BIGIP-NAME-005|tclsh|triple|0|P
OUT BNC|BIGIP-NAME-005|tclsh|many|0|P
OUT BNC|BIGIP-NAME-005|tclsh|relrun|0|P
OUT BNC|BIGIP-NAME-005|tclsh|innsev|0|P
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
