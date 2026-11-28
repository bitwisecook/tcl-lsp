# BIGIP-NAME-061: The `tmsh::` command namespace (tmsh `cli script`)

## Question

Is `tmsh` a real Tcl namespace, are its commands visible to `namespace which` and `info commands`, and are they reachable from another namespace?

The registry lists `tmsh::*` commands by qualified name (`rust/tcl-registry/src/commands/iapps/tmsh__*.rs`); the resolver must know whether they follow ordinary relative-qualified lookup.

Filed under [bigip-name-061](../bigip/questions/bigip-name-061.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c61 {
proc script::run {} {
    set bnc_id BIGIP-NAME-061
    set bnc_obs {
        nsex  {list [namespace exists ::tmsh] [namespace exists ::script] [namespace exists ::iapp]}
        which {list [namespace which -command tmsh::version] [namespace which -command ::tmsh::version] [namespace which -command tmsh::get_field_value]}
        count {list [llength [info commands]] [llength [info commands ::tmsh::*]] [llength [info procs ::tmsh::*]]}
        names {lrange [lsort [info commands ::tmsh::*]] 0 7}
        rel   {namespace eval ::bnq61 {namespace which -command tmsh::version}}
        call  {set c tmsh::version; $c}
        kids  {lsort [namespace children ::]}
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
OUT BNC|BIGIP-NAME-061|cli|nsex|0|1 1 0
OUT BNC|BIGIP-NAME-061|cli|which|0|::tmsh::version ::tmsh::version ::tmsh::get_field_value
OUT BNC|BIGIP-NAME-061|cli|count|0|94 43 0
OUT BNC|BIGIP-NAME-061|cli|names|0|::tmsh::add_help ::tmsh::add_tabc ::tmsh::begin_transaction ::tmsh::builtin_help ::tmsh::builtin_tabc ::tmsh::cancel_transaction ::tmsh::cd ::tmsh::clear_screen
OUT BNC|BIGIP-NAME-061|cli|rel|0|::tmsh::version
OUT BNC|BIGIP-NAME-061|cli|call|0|21.1.0.1
OUT BNC|BIGIP-NAME-061|cli|kids|0|::bnq61 ::istats ::pkg ::script ::tcl ::tmsh
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
