# BIGIP-NAME-018: `namespace current`, `parent`, `children` and their missing-namespace messages (iApp implementation)

## Question

What do the three queries return, and which wording does a missing namespace produce?

`report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`) has an 8.4-only `legacy` branch: `unknown namespace "…" in namespace <sub> command`. 8.5 and later say `namespace "…" not found`. F5 is assumed to use the 8.4 wording.

Filed under [bigip-name-018](../bigip/questions/bigip-name-018.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a18 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-018
set bnc_obs {
        def     {namespace eval ::bnq18::kid {}; list}
        cur     {namespace eval ::bnq18::kid {list [namespace current] [namespace parent]}}
        parg    {list [namespace parent ::bnq18::kid] [namespace parent ::bnq18] [namespace parent ::]}
        kids    {list [namespace children ::bnq18] [namespace children :: ::bnq18*] [namespace children ::bnq18::kid]}
        parmiss {namespace parent ::bnq18::none}
        kidmiss {namespace children ::bnq18::none}
        relmiss {namespace eval ::bnq18 {namespace children none}}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_6d6ddbb3.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a18_svc template /Common/bnc_a18
LOG(create) BNC|BIGIP-NAME-018|iapp|def|0|
LOG(create) BNC|BIGIP-NAME-018|iapp|cur|0|::bnq18::kid ::bnq18
LOG(create) BNC|BIGIP-NAME-018|iapp|parg|0|::bnq18 :: {}
LOG(create) BNC|BIGIP-NAME-018|iapp|kids|0|::bnq18::kid ::bnq18 {}
LOG(create) BNC|BIGIP-NAME-018|iapp|parmiss|1|unknown namespace "::bnq18::none" in namespace parent command
LOG(create) BNC|BIGIP-NAME-018|iapp|kidmiss|1|unknown namespace "::bnq18::none" in namespace children command
LOG(create) BNC|BIGIP-NAME-018|iapp|relmiss|1|unknown namespace "none" in namespace children command
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
