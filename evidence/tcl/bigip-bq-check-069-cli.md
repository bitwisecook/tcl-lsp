# BIGIP-NAME-069: Which `proc` body formations define a procedure outside TMM (tmsh `cli script`)

## Question

In a tmsh cli script and an iApp implementation, is `proc` the stock handler, which takes its body as an evaluated value (quoted, bare, computed, built with `list`), or does the host restrict the body to a braced literal as the TMM rule loader does?

`procedure_definition_body_policy` (`rust/tcl-registry/src/native_procedure.rs`) answers `BracedLiteralEstablished` for `Family::F5Tcl`: a braced body defines the procedure and its body is analysed; any other formation is undecided, so the definition completes unknown and nothing after it in the script is proved. The measured answer replaces that row with `EvaluatedValue` or `OriginalBracedLiteral`.

Filed under [bigip-name-069](../bigip/questions/bigip-name-069.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c69 {
proc script::run {} {
    set bnc_id BIGIP-NAME-069
    set bnc_obs {
        braced   {proc ::bnq69a {} {return a}; ::bnq69a}
        quoted   {proc ::bnq69b {} "return b"; ::bnq69b}
        bare     {proc ::bnq69c {} list; ::bnq69c}
        computed {set bnq69body {return d}; proc ::bnq69d {} $bnq69body; ::bnq69d}
        built    {proc ::bnq69e {} [list return e]; ::bnq69e}
        bodyof   {list [info body ::bnq69b] [info body ::bnq69d]}
        clean    {foreach c [info commands ::bnq69*] {rename $c {}}; catch {unset ::bnq69body}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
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
OUT BNC|BIGIP-NAME-069|cli|braced|0|a
OUT BNC|BIGIP-NAME-069|cli|quoted|0|b
OUT BNC|BIGIP-NAME-069|cli|bare|0|
OUT BNC|BIGIP-NAME-069|cli|computed|0|d
OUT BNC|BIGIP-NAME-069|cli|built|0|e
OUT BNC|BIGIP-NAME-069|cli|bodyof|0|{return b} {return d}
OUT BNC|BIGIP-NAME-069|cli|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
