# BIGIP-NAME-031: Array element names given to commands (`set name(index)`) (iApp implementation)

## Question

Where does a combined `name(index)` operand split, and which bytes may the index contain?

Selects `NativeNameProtocol::combined_variable_input` (`rust/tcl-syntax/src/naming/native.rs`) and `split_array_name` / `split_element_ref` (`rust/tcl-syntax/src/naming.rs`): first `(` to final `)`.

Filed under [bigip-name-031](../bigip/questions/bigip-name-031.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a31 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-031
set bnc_obs {
        basic   {set bnq31a(k) 1; list [array exists bnq31a] [array names bnq31a]}
        nested  {set {bnq31a(x(y))} 2; lsort [array names bnq31a]}
        space   {set {bnq31a(a b)} 3; set {bnq31a(a b)}}
        empty   {set bnq31a() 4; set bnq31a()}
        colons  {set {bnq31a(p::q)} 5; set {bnq31a(p::q)}}
        nsarr   {namespace eval ::bnq31 {}; set ::bnq31::arr(k) 6; list [array exists ::bnq31::arr] [set ::bnq31::arr(k)]}
        tail    {set {bnq31b(k)x} 7; list [array exists bnq31b] [info exists {bnq31b(k)x}]}
        scalarr {set bnq31s 1; set bnq31s(k) 2}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_e837536e.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a31_svc template /Common/bnc_a31
LOG(create) BNC|BIGIP-NAME-031|iapp|basic|0|1 k
LOG(create) BNC|BIGIP-NAME-031|iapp|nested|0|k x(y)
LOG(create) BNC|BIGIP-NAME-031|iapp|space|0|3
LOG(create) BNC|BIGIP-NAME-031|iapp|empty|0|4
LOG(create) BNC|BIGIP-NAME-031|iapp|colons|0|5
LOG(create) BNC|BIGIP-NAME-031|iapp|nsarr|0|1 6
LOG(create) BNC|BIGIP-NAME-031|iapp|tail|0|0 1
LOG(create) BNC|BIGIP-NAME-031|iapp|scalarr|1|can't set "bnq31s(k)": variable isn't array
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
