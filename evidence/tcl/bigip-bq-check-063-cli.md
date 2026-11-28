# BIGIP-NAME-063: cli script argument variables `tmsh::argc` and `tmsh::argv` (tmsh `cli script`)

## Question

Are the script arguments ordinary namespace variables `::tmsh::argc` / `::tmsh::argv`, and which variables exist in `::tmsh` and `::script`?

The analyser resolves `$tmsh::argv` as a qualified variable; it needs to know the namespace exists and the variables are real (`NativeNameProtocol::variable_root_input` qualified branch).

Filed under [bigip-name-063](../bigip/questions/bigip-name-063.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c63 {
proc script::run {} {
    set bnc_id BIGIP-NAME-063
    set bnc_obs {
        argv  {list [info exists tmsh::argc] [info exists ::tmsh::argv] [catch {set tmsh::argv} m] $m}
        vars  {lsort [info vars ::tmsh::*]}
        svars {lsort [info vars ::script::*]}
        which {list [namespace which -variable tmsh::argv] [namespace which -variable ::tmsh::argv]}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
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
OUT BNC|BIGIP-NAME-063|cli|argv|0|1 1 0 {/Common/bnc_c63 one {two words}}
OUT BNC|BIGIP-NAME-063|cli|vars|0|::tmsh::argc ::tmsh::argv ::tmsh::csh
OUT BNC|BIGIP-NAME-063|cli|svars|0|
OUT BNC|BIGIP-NAME-063|cli|which|0|::tmsh::argv ::tmsh::argv
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
