# BIGIP-NAME-003: Global fallback; no walk through ancestor namespaces (on-box `tclsh8.4`)

## Question

When the current namespace lacks the command, is the global namespace the only fallback (no parent namespaces, no `namespace path`)?

Same resolver. 8.4 has no `namespace path`, so the candidate list is exactly current, then global (`command_resolution_vectors.txt`, rows `::a::b | - | ::a::helper | helper | -`).

Filed under [bigip-name-003](../bigip/questions/bigip-name-003.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-003
set bnc_obs {
        def    {namespace eval ::bnq3::kid {}; proc ::bnq3::bnq3anc {} {return PARENT}; proc ::bnq3glob {} {return GLOBAL}; list}
        fallbk {namespace eval ::bnq3::kid {bnq3glob}}
        ancest {namespace eval ::bnq3::kid {bnq3anc}}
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
OUT BNC|BIGIP-NAME-003|tclsh|def|0|
OUT BNC|BIGIP-NAME-003|tclsh|fallbk|0|GLOBAL
OUT BNC|BIGIP-NAME-003|tclsh|ancest|1|invalid command name "bnq3anc"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
