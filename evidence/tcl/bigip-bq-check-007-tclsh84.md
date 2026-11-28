# BIGIP-NAME-007: Single colons are ordinary name characters; leading `:` in a namespace (on-box `tclsh8.4`)

## Question

Is a lone `:` an ordinary character in a command name, and is a `proc` whose name starts with `:` refused inside a non-global namespace?

The lone-colon rows of `command_resolution_vectors.txt` carry `8.4-8.5=!ERROR` for a leading-colon proc in a non-global namespace; F5 is assumed to take the 8.4 column. Publication goes through `NativeNameProtocol::command_publication_input` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-007](../bigip/questions/bigip-name-007.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-007
set bnc_obs {
        def   {namespace eval ::bnq7 {}; proc ::bnq7::a:b {} {return MID}; proc ::bnq7::c: {} {return END}; proc ::bnq7:g {} {return GLOBALCOLON}; list}
        mid   {::bnq7::a:b}
        end   {::bnq7::c:}
        glob  {bnq7:g}
        which {namespace eval ::bnq7 {namespace which -command c:}}
        lead  {set c [catch {namespace eval ::bnq7 {proc :bnq7l {} {return LEAD}}} m]; catch {rename :bnq7l {}}; list $c $m}
        leadg {proc :bnq7g {} {return LEADG}; set r [:bnq7g]; rename :bnq7g {}; set r}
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
OUT BNC|BIGIP-NAME-007|tclsh|def|0|
OUT BNC|BIGIP-NAME-007|tclsh|mid|0|MID
OUT BNC|BIGIP-NAME-007|tclsh|end|0|END
OUT BNC|BIGIP-NAME-007|tclsh|glob|0|GLOBALCOLON
OUT BNC|BIGIP-NAME-007|tclsh|which|0|::bnq7::c:
OUT BNC|BIGIP-NAME-007|tclsh|lead|0|1 {can't create procedure ":bnq7l" in non-global namespace with name starting with ":"}
OUT BNC|BIGIP-NAME-007|tclsh|leadg|0|LEADG
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
