# BIGIP-NAME-030: `uplevel` level forms (tmsh `cli script`)

## Question

Do `uplevel 1`, the default level and `#0` evaluate in the expected frame and namespace, and what does `info level` report?

Frame targets for forwarded names come from the frame kinds in `variable_resolution_vectors.txt`; the harness in this document also depends on `uplevel #0` reaching the global frame.

Filed under [bigip-name-030](../bigip/questions/bigip-name-030.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c30 {
proc script::run {} {
    set bnc_id BIGIP-NAME-030
    set bnc_obs {
        one   {proc ::bnq30u {} {uplevel 1 {set x UP}}; proc ::bnq30c {} {set x 0; ::bnq30u; return $x}; ::bnq30c}
        deflt {proc ::bnq30u2 {} {uplevel {set x DEF}}; proc ::bnq30c2 {} {set x 0; ::bnq30u2; return $x}; ::bnq30c2}
        abs   {proc ::bnq30u3 {} {uplevel #0 {set bnq30g ABS}}; ::bnq30u3; set ::bnq30g}
        ns    {proc ::bnq30u4 {} {uplevel 1 {namespace current}}; namespace eval ::bnq30 {::bnq30u4}}
        level {proc ::bnq30l {} {info level}; proc ::bnq30l2 {} {::bnq30l}; list [info level] [::bnq30l] [::bnq30l2]}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, tmsh `cli script`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh run cli script`, standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
RUN rc=0
OUT BNC|BIGIP-NAME-030|cli|one|0|UP
OUT BNC|BIGIP-NAME-030|cli|deflt|0|DEF
OUT BNC|BIGIP-NAME-030|cli|abs|0|ABS
OUT BNC|BIGIP-NAME-030|cli|ns|0|::bnq30
OUT BNC|BIGIP-NAME-030|cli|level|0|0 1 2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
