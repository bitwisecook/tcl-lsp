# BIGIP-NAME-036: Qualified names followed by `(` (iApp implementation)

## Question

Does `$ns::arr(k)` read an element of a namespace array, and does `$ns::(k)` read the array whose simple name is empty?

Selects `variable_reference_root_bytes` (`rust/tcl-syntax/src/naming.rs`) and `scan_var_ref`: the name part includes the `::` runs, the index starts at `(`.

Filed under [bigip-name-036](../bigip/questions/bigip-name-036.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a36 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-036
set bnc_obs {
        def    {namespace eval ::bnq36 {variable arr; set arr(k) NSARR; variable {}; set (e) EMPTYNAME}; set bnq36i k; list}
        qual   {set r $::bnq36::arr(k)}
        rel    {set r $bnq36::arr(k)}
        idx    {set r $::bnq36::arr($bnq36i)}
        braced {set r ${::bnq36::arr(k)}}
        etail  {set r $::bnq36::(e)}
        clean  {catch {unset {}}; list}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_0b4058cb.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a36_svc template /Common/bnc_a36
LOG(create) BNC|BIGIP-NAME-036|iapp|def|0|
LOG(create) BNC|BIGIP-NAME-036|iapp|qual|0|NSARR
LOG(create) BNC|BIGIP-NAME-036|iapp|rel|0|NSARR
LOG(create) BNC|BIGIP-NAME-036|iapp|idx|0|NSARR
LOG(create) BNC|BIGIP-NAME-036|iapp|braced|0|NSARR
LOG(create) BNC|BIGIP-NAME-036|iapp|etail|0|EMPTYNAME
LOG(create) BNC|BIGIP-NAME-036|iapp|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
