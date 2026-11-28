# BIGIP-NAME-059: Inventory of namespaces and commands in TMM (on-box `tclsh8.4`)

## Question

Which child namespaces of `::` exist in the TMM interpreter, and how many commands and procs does it hold?

Cross-checks the registry's protocol namespace list (`ProtocolNamespaceSpec`, `rust/tcl-registry/src/profiles.rs`) against the interpreter, from the interpreter's side.

Filed under [bigip-name-059](../bigip/questions/bigip-name-059.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-059
set bnc_obs {
        total {list [llength [info commands]] [llength [info procs]] [llength [namespace children ::]]}
        ns0   {lrange [lsort [namespace children ::]] 0 11}
        ns1   {lrange [lsort [namespace children ::]] 12 23}
        ns2   {lrange [lsort [namespace children ::]] 24 35}
        ns3   {lrange [lsort [namespace children ::]] 36 47}
        ns4   {lrange [lsort [namespace children ::]] 48 end}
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
OUT BNC|BIGIP-NAME-059|tclsh|total|0|85 7 1
OUT BNC|BIGIP-NAME-059|tclsh|ns0|0|::tcl
OUT BNC|BIGIP-NAME-059|tclsh|ns1|0|
OUT BNC|BIGIP-NAME-059|tclsh|ns2|0|
OUT BNC|BIGIP-NAME-059|tclsh|ns3|0|
OUT BNC|BIGIP-NAME-059|tclsh|ns4|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
