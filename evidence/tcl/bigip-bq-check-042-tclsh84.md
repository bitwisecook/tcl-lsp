# BIGIP-NAME-042: `info procs`, `info args`, `info body`, `info default` with qualified names (on-box `tclsh8.4`)

## Question

Do the proc introspection commands accept qualified names and patterns, and which spelling does `info procs` return?

Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`).

Filed under [bigip-name-042](../bigip/questions/bigip-name-042.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-042
set bnc_obs {
        def     {namespace eval ::bnq42 {}; proc ::bnq42::p {a {b 2} args} {return body}; proc ::bnq42g {x} {return g}; list}
        procs   {lsort [info procs ::bnq42::*]}
        bare    {list [info procs bnq42g] [info procs ::bnq42g]}
        inns    {namespace eval ::bnq42 {info procs p}}
        args    {info args ::bnq42::p}
        body    {info body ::bnq42::p}
        deflt   {list [info default ::bnq42::p b d] $d}
        notproc {info body ::bnq42::none}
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
OUT BNC|BIGIP-NAME-042|tclsh|def|0|
OUT BNC|BIGIP-NAME-042|tclsh|procs|0|::bnq42::p
OUT BNC|BIGIP-NAME-042|tclsh|bare|0|bnq42g ::bnq42g
OUT BNC|BIGIP-NAME-042|tclsh|inns|0|p
OUT BNC|BIGIP-NAME-042|tclsh|args|0|a b args
OUT BNC|BIGIP-NAME-042|tclsh|body|0|return body
OUT BNC|BIGIP-NAME-042|tclsh|deflt|0|1 2
OUT BNC|BIGIP-NAME-042|tclsh|notproc|1|"::bnq42::none" isn't a procedure
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
