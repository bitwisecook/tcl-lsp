# BIGIP-NAME-040: `proc` with a qualified name whose namespace does not exist (on-box `tclsh8.4`)

## Question

Does `proc` refuse to create a command in a missing namespace (it never creates namespaces)?

Selects `NativeNameProtocol::command_publication_slot` (`rust/tcl-syntax/src/naming/native.rs`); definition sites in a missing namespace are diagnosed by the analyser.

Filed under [bigip-name-040](../bigip/questions/bigip-name-040.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-040
set bnc_obs {
        missing {proc ::bnq40none::p {} {return X}}
        relmiss {proc bnq40none::p {} {return X}}
        created {namespace exists ::bnq40none}
        ok      {namespace eval ::bnq40 {}; proc ::bnq40::p {} {return OK}; ::bnq40::p}
        relok   {proc bnq40::q {} {return REL}; ::bnq40::q}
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
OUT BNC|BIGIP-NAME-040|tclsh|missing|1|can't create procedure "::bnq40none::p": unknown namespace
OUT BNC|BIGIP-NAME-040|tclsh|relmiss|1|can't create procedure "bnq40none::p": unknown namespace
OUT BNC|BIGIP-NAME-040|tclsh|created|0|0
OUT BNC|BIGIP-NAME-040|tclsh|ok|0|OK
OUT BNC|BIGIP-NAME-040|tclsh|relok|0|REL
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
