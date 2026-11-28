# BIGIP-NAME-009: `namespace origin` (iApp implementation)

## Question

Does `namespace origin` follow an import to its source, return a plain command's own name, and fail with `invalid command name` for a missing one?

Import chains and origin reports are modelled from the import rows of `namespace_op_vectors.txt`; consumers use them to navigate from an imported name to its definition.

Filed under [bigip-name-009](../bigip/questions/bigip-name-009.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a9 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-009
set bnc_obs {
        def   {namespace eval ::bnq9a {namespace export p}; proc ::bnq9a::p {} {return A}; namespace eval ::bnq9b {namespace import ::bnq9a::p}; list}
        imp   {namespace origin ::bnq9b::p}
        plain {namespace origin ::bnq9a::p}
        built {namespace origin set}
        miss  {namespace origin ::bnq9b::none}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_fcebfc22.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a9_svc template /Common/bnc_a9
LOG(create) BNC|BIGIP-NAME-009|iapp|def|0|
LOG(create) BNC|BIGIP-NAME-009|iapp|imp|0|::bnq9a::p
LOG(create) BNC|BIGIP-NAME-009|iapp|plain|0|::bnq9a::p
LOG(create) BNC|BIGIP-NAME-009|iapp|built|0|::set
LOG(create) BNC|BIGIP-NAME-009|iapp|miss|1|invalid command name "::bnq9b::none"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
