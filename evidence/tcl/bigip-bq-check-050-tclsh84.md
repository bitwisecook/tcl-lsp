# BIGIP-NAME-050: Bare variables in `RULE_INIT` (on-box `tclsh8.4`)

## Question

Does the `RULE_INIT` body run at the global level, and is a bare variable set there a global variable?

Decides whether names in `RULE_INIT` are frame-local or global for the analyser (`source_variable_name_is_frame_local`, `rust/tcl-syntax/src/naming.rs`) and whether `MeasuredBigIpNameScope` needs a `RULE_INIT` member.

Filed under [bigip-name-050](../bigip/questions/bigip-name-050.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-050
set bnc_obs {
        frame  {list [info level] [namespace current]}
        local  {list [info exists bnq50bare] [info locals bnq50*] [info vars bnq50*] [info globals bnq50*]}
        global {uplevel #0 {list [info exists bnq50bare] [info exists ::bnq50bare] [info level]}}
        upl    {uplevel #0 {set bnq50g G}; list [info exists bnq50g] [info exists ::bnq50g]}
        clean  {catch {unset bnq50bare}; catch {unset ::bnq50g}; list}
}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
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
OUT BNC|BIGIP-NAME-050|tclsh|frame|0|0 ::
OUT BNC|BIGIP-NAME-050|tclsh|local|0|0 {} {} {}
OUT BNC|BIGIP-NAME-050|tclsh|global|0|0 0 0
OUT BNC|BIGIP-NAME-050|tclsh|upl|0|1 1
OUT BNC|BIGIP-NAME-050|tclsh|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
