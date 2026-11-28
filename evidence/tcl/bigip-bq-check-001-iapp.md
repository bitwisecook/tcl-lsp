# BIGIP-NAME-001: Interpreter identity and execution frame (iApp implementation)

## Question

Which Tcl does this environment report, in which namespace and at which call level does the script body run, and what is the `namespace` subcommand table?

Every other result is filed against this identity. `Family::F5_FORK_POINT` (`rust/tcl-dialect/src/model/family.rs`) pins the fork at 8.4.6; `BigIpExecutionContext` (`rust/tcl-dialect/src/model/bigip_execution_context.rs`) records 152 commands for TMM and 95 for the tmsh-hosted contexts.

Filed under [bigip-name-001](../bigip/questions/bigip-name-001.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a1 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-001
set bnc_obs {
        ver   {list [info patchlevel] [info tclversion] [info exists ::tcl_patchLevel] [package provide Tcl]}
        frame {list [namespace current] [info level]}
        count {list [llength [info commands]] [llength [info procs]] [llength [namespace children ::]]}
        nssub {catch {namespace bnq1bogus} m; set m}
        plat  {lsort [array names ::tcl_platform]}
        tmm   {list [catch {set c TMM::cmp_count; $c} n] $n}
        tmsh  {list [catch {set c tmsh::version; $c} v] $v}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_cef5bae9.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a1_svc template /Common/bnc_a1
LOG(create) BNC|BIGIP-NAME-001|iapp|ver|0|8.4.6 8.4 1 8.4
LOG(create) BNC|BIGIP-NAME-001|iapp|frame|0|:: 0
LOG(create) BNC|BIGIP-NAME-001|iapp|count|0|95 13 9
LOG(create) BNC|BIGIP-NAME-001|iapp|nssub|0|bad option "bnq1bogus": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which
LOG(create) BNC|BIGIP-NAME-001|iapp|plat|0|byteOrder machine os osVersion platform user wordSize
LOG(create) BNC|BIGIP-NAME-001|iapp|tmm|0|1 {invalid command name "TMM::cmp_count"}
LOG(create) BNC|BIGIP-NAME-001|iapp|tmsh|0|0 21.1.0.1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
