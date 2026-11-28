# BIGIP-NAME-061: The `tmsh::` command namespace (iApp implementation)

## Question

Is `tmsh` a real Tcl namespace, are its commands visible to `namespace which` and `info commands`, and are they reachable from another namespace?

The registry lists `tmsh::*` commands by qualified name (`rust/tcl-registry/src/commands/iapps/tmsh__*.rs`); the resolver must know whether they follow ordinary relative-qualified lookup.

Filed under [bigip-name-061](../bigip/questions/bigip-name-061.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a61 {
  actions { definition {
    implementation {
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
    set bnc_f [open /var/tmp/bnc_chk_e94dc00b.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
    }
    presentation {
    }
  } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
CREATE rc=0 $ tmsh create sys application service bnc_a61_svc template /Common/bnc_a61
LOG(create) BNC|BIGIP-NAME-061|iapp|nsex|0|1 1 1
LOG(create) BNC|BIGIP-NAME-061|iapp|which|0|::tmsh::version ::tmsh::version ::tmsh::get_field_value
LOG(create) BNC|BIGIP-NAME-061|iapp|count|0|95 33 0
LOG(create) BNC|BIGIP-NAME-061|iapp|names|0|::tmsh::cd ::tmsh::cp ::tmsh::create ::tmsh::delete ::tmsh::expand_macro ::tmsh::generate ::tmsh::get_config ::tmsh::get_field_names
LOG(create) BNC|BIGIP-NAME-061|iapp|rel|0|::tmsh::version
LOG(create) BNC|BIGIP-NAME-061|iapp|call|0|21.1.0.1
LOG(create) BNC|BIGIP-NAME-061|iapp|kids|0|::bnq61 ::dom ::iapp ::istats ::pkg ::script ::tcl ::tmsh ::xml ::xslt
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
