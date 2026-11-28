# BIGIP-NAME-011: `rename` to and from qualified names (on-box `tclsh8.4`)

## Question

Does `rename` move a command between namespaces, create a missing destination namespace, and report the three failure messages?

Selects `NativeNameProtocol::rename_source_input`, `rename_destination_slot` and `rename_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-011](../bigip/questions/bigip-name-011.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-011
set bnc_obs {
        def     {namespace eval ::bnq11a {variable v A}; namespace eval ::bnq11b {variable v B}; proc ::bnq11a::p {} {variable v; return $v}; proc ::bnq11a::s {} {return S}; list}
        move    {rename ::bnq11a::p ::bnq11b::q; list [::bnq11b::q] [namespace which -command ::bnq11a::p]}
        toexist {rename ::bnq11b::q ::bnq11a::s}
        nosrc   {rename ::bnq11a::none ::bnq11a::t}
        delmiss {rename ::bnq11a::none {}}
        tonew   {rename ::bnq11a::s ::bnq11new::r; list [namespace exists ::bnq11new] [namespace which -command ::bnq11new::r]}
        delete  {rename ::bnq11b::q {}; namespace which -command ::bnq11b::q}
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
OUT BNC|BIGIP-NAME-011|tclsh|def|0|
OUT BNC|BIGIP-NAME-011|tclsh|move|0|B {}
OUT BNC|BIGIP-NAME-011|tclsh|toexist|1|can't rename to "::bnq11a::s": command already exists
OUT BNC|BIGIP-NAME-011|tclsh|nosrc|1|can't rename "::bnq11a::none": command doesn't exist
OUT BNC|BIGIP-NAME-011|tclsh|delmiss|1|can't delete "::bnq11a::none": command doesn't exist
OUT BNC|BIGIP-NAME-011|tclsh|tonew|0|1 ::bnq11new::r
OUT BNC|BIGIP-NAME-011|tclsh|delete|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
