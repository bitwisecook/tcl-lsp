# BIGIP-NAME-032: Variable names with unusual bytes (iApp implementation)

## Question

Are the empty name, names containing `$` or braces, and names or indices containing a NUL byte distinct variables?

`NativeNameProtocol::variable_root_input` selects the C-string extent (cut at NUL) for `C(V8_4)`, while `ObservedBigIpNamePolicy::variable_input` (`rust/tcl-syntax/src/naming/execution_policy.rs`) keeps the full counted key for the one measured scope. This check decides which holds elsewhere.

Filed under [bigip-name-032](../bigip/questions/bigip-name-032.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a32 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-032
set bnc_obs {
        empty  {set {} E; set r [set {}]; unset {}; set r}
        dollar {set {$bnq32} D; set r [set {$bnq32}]; unset {$bnq32}; set r}
        brace  {set {bnq32{a}} B; set {bnq32{a}}}
        nul    {set n bnq32[binary format H* 00]x; set $n NUL; set ::bnq32 PLAIN; set r [list [string length $n] [set $n] [set ::bnq32] [info exists $n]]; unset $n; set r}
        nulidx {set k a[binary format H* 00]b; set bnq32arr($k) NULIDX; set bnq32arr(a) SHORT; list [string length $k] [set bnq32arr($k)] [set bnq32arr(a)] [array size bnq32arr]}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_ba2a771d.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a32_svc template /Common/bnc_a32
LOG(create) BNC|BIGIP-NAME-032|iapp|empty|0|E
LOG(create) BNC|BIGIP-NAME-032|iapp|dollar|0|D
LOG(create) BNC|BIGIP-NAME-032|iapp|brace|0|B
LOG(create) BNC|BIGIP-NAME-032|iapp|nul|0|7 NUL PLAIN 1
LOG(create) BNC|BIGIP-NAME-032|iapp|nulidx|0|3 NULIDX SHORT 2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
