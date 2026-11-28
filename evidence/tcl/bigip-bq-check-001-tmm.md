# BIGIP-NAME-001: Interpreter identity and execution frame (TMM `RULE_INIT`)

## Question

Which Tcl does this environment report, in which namespace and at which call level does the script body run, and what is the `namespace` subcommand table?

Every other result is filed against this identity. `Family::F5_FORK_POINT` (`rust/tcl-dialect/src/model/family.rs`) pins the fork at 8.4.6; `BigIpExecutionContext` (`rust/tcl-dialect/src/model/bigip_execution_context.rs`) records 152 commands for TMM and 95 for the tmsh-hosted contexts.

Filed under [bigip-name-001](../bigip/questions/bigip-name-001.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r1 {
when RULE_INIT {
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
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BNC|BIGIP-NAME-001|tmm0|count|0|152 0 131
LOG BNC|BIGIP-NAME-001|tmm0|frame|0|:: 0
LOG BNC|BIGIP-NAME-001|tmm0|nssub|0|bad option "bnq1bogus": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which
LOG BNC|BIGIP-NAME-001|tmm0|plat|0|byteOrder machine os osVersion platform tmmVersion wordSize
LOG BNC|BIGIP-NAME-001|tmm0|tmm|0|0 4
LOG BNC|BIGIP-NAME-001|tmm0|tmsh|0|1 {invalid command name "tmsh::version"}
LOG BNC|BIGIP-NAME-001|tmm0|ver|0|8.4.6 8.4 1 8.4
LOG BNC|BIGIP-NAME-001|tmm1|count|0|152 0 131
LOG BNC|BIGIP-NAME-001|tmm1|frame|0|:: 0
LOG BNC|BIGIP-NAME-001|tmm1|nssub|0|bad option "bnq1bogus": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which
LOG BNC|BIGIP-NAME-001|tmm1|plat|0|byteOrder machine os osVersion platform tmmVersion wordSize
LOG BNC|BIGIP-NAME-001|tmm1|tmm|0|0 4
LOG BNC|BIGIP-NAME-001|tmm1|tmsh|0|1 {invalid command name "tmsh::version"}
LOG BNC|BIGIP-NAME-001|tmm1|ver|0|8.4.6 8.4 1 8.4
LOG BNC|BIGIP-NAME-001|tmm2|count|0|152 0 131
LOG BNC|BIGIP-NAME-001|tmm2|frame|0|:: 0
LOG BNC|BIGIP-NAME-001|tmm2|nssub|0|bad option "bnq1bogus": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which
LOG BNC|BIGIP-NAME-001|tmm2|plat|0|byteOrder machine os osVersion platform tmmVersion wordSize
LOG BNC|BIGIP-NAME-001|tmm2|tmm|0|0 4
LOG BNC|BIGIP-NAME-001|tmm2|tmsh|0|1 {invalid command name "tmsh::version"}
LOG BNC|BIGIP-NAME-001|tmm2|ver|0|8.4.6 8.4 1 8.4
LOG BNC|BIGIP-NAME-001|tmm3|count|0|152 0 131
LOG BNC|BIGIP-NAME-001|tmm3|frame|0|:: 0
LOG BNC|BIGIP-NAME-001|tmm3|nssub|0|bad option "bnq1bogus": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which
LOG BNC|BIGIP-NAME-001|tmm3|plat|0|byteOrder machine os osVersion platform tmmVersion wordSize
LOG BNC|BIGIP-NAME-001|tmm3|tmm|0|0 4
LOG BNC|BIGIP-NAME-001|tmm3|tmsh|0|1 {invalid command name "tmsh::version"}
LOG BNC|BIGIP-NAME-001|tmm3|ver|0|8.4.6 8.4 1 8.4
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
