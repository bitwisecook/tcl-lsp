# BIGIP-NAME-066: The `iapp::` procs (iApp implementation)

## Question

Are the `iapp::` helper commands Tcl procs in a real `::iapp` namespace supplied by a package, and are they reachable from another namespace?

The registry lists `iapp::*` commands (`rust/tcl-registry/src/commands/iapps/iapp__*.rs`). If they are procs defined with relative names inside `namespace eval`, the tmsh proc-placement behaviour (BIGIP-NAME-041) decides where they really are.

Filed under [bigip-name-066](../bigip/questions/bigip-name-066.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a66 {
  actions { definition {
    implementation {
        set bnc_id BIGIP-NAME-066
        set bnc_obs {
            pkg   {list [catch {package present iapp} m] $m [namespace exists ::iapp]}
            procs {list [llength [info procs ::iapp::*]] [llength [info commands ::iapp::*]] [lrange [lsort [info procs ::iapp::*]] 0 5]}
            which {list [namespace which -command iapp::conf] [namespace which -command ::iapp::conf] [namespace which -command ::conf]}
            rel   {namespace eval ::bnq66 {namespace which -command iapp::conf}}
            vars  {lrange [lsort [info vars ::iapp::*]] 0 7}
        }
        set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
        catch {uplevel #0 $bnc_w}
        foreach {bnc_l bnc_s} $bnc_obs {
            set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
            set bnc_f [open /var/tmp/bnc_chk_ae8f2a63.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
        }
        catch {uplevel #0 $bnc_w}
    }
    presentation { }
  } }
}
sys application service /Common/bnc_a66_svc { template /Common/bnc_a66 }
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
RUN rc=0
LOG BNC|BIGIP-NAME-066|iapp|pkg|0|0 1.5.3 1
LOG BNC|BIGIP-NAME-066|iapp|procs|0|19 19 {::iapp::apm_config ::iapp::conf ::iapp::debug ::iapp::destination ::iapp::downgrade_template ::iapp::get_ca_certs}
LOG BNC|BIGIP-NAME-066|iapp|which|0|::iapp::conf ::iapp::conf {}
LOG BNC|BIGIP-NAME-066|iapp|rel|0|::iapp::conf
LOG BNC|BIGIP-NAME-066|iapp|vars|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
