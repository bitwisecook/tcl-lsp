# BIGIP-NAME-048: Is `static` a Tcl namespace? (on-box `tclsh8.4`)

## Question

Is `static::x` a variable in a real namespace `::static`: does `namespace exists ::static` hold, do `::static::x` and `static::x` name the same cell, and is it visible to `info vars` and `namespace which`?

The simulator stores `static::` cells through namespace machinery (`AuthoredTmmStaticPolicy` in `rust/tcl-runtime-api/src/authored_tmm.rs`, `rust/tcl-vm/src/interp/authored_tmm_static.rs`), and `ObservedBigIpNamePolicy` refuses every qualified name including `static::x`. Whether TMM treats `static` as an ordinary namespace is not measured.

Filed under [bigip-name-048](../bigip/questions/bigip-name-048.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-048
set bnc_obs {
        nsex  {list [namespace exists ::static] [namespace exists static] [expr {[lsearch -exact [namespace children ::] ::static] >= 0}]}
        exist {list [info exists static::bnq48] [info exists ::static::bnq48] [info exists :::static::bnq48]}
        read  {list [catch {set ::static::bnq48} a] $a}
        vars  {list [info vars ::static::bnq48*] [info vars static::bnq48*] [namespace which -variable static::bnq48]}
        write {set ::static::bnq48w ABS; list [info exists static::bnq48w] [set static::bnq48w]}
        link  {proc ::bnq48p {} {global static::bnq48; return $bnq48}; ::bnq48p}
        other {namespace eval ::bnq48ns {list [info exists static::bnq48] [catch {set static::bnq48} m] $m}}
        clean {unset static::bnq48; catch {unset static::bnq48w}; info exists static::bnq48}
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
OUT BNC|BIGIP-NAME-048|tclsh|nsex|0|0 0 0
OUT BNC|BIGIP-NAME-048|tclsh|exist|0|0 0 0
OUT BNC|BIGIP-NAME-048|tclsh|read|0|1 {can't read "::static::bnq48": no such variable}
OUT BNC|BIGIP-NAME-048|tclsh|vars|0|{} {} {}
OUT BNC|BIGIP-NAME-048|tclsh|write|1|can't set "::static::bnq48w": parent namespace doesn't exist
OUT BNC|BIGIP-NAME-048|tclsh|link|1|can't access "static::bnq48": parent namespace doesn't exist
OUT BNC|BIGIP-NAME-048|tclsh|other|0|0 1 {can't read "static::bnq48": no such variable}
OUT BNC|BIGIP-NAME-048|tclsh|clean|1|can't unset "static::bnq48": no such variable
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
