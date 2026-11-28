# BIGIP-NAME-011: `rename` to and from qualified names (iApp implementation)

## Question

Does `rename` move a command between namespaces, create a missing destination namespace, and report the three failure messages?

Selects `NativeNameProtocol::rename_source_input`, `rename_destination_slot` and `rename_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`).

Filed under [bigip-name-011](../bigip/questions/bigip-name-011.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a11 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-011
set bnc_obs {
        def     {namespace eval ::bnq11a {variable v A}; namespace eval ::bnq11b {variable v B}; proc ::bnq11a::p {} {variable v; return $v}; proc ::bnq11a::s {} {return S}; list}
        move    {rename ::bnq11a::p ::bnq11b::q; list [::bnq11b::q] [namespace which -command ::bnq11a::p]}
        toexist {rename ::bnq11b::q ::bnq11a::s}
        nosrc   {rename ::bnq11a::none ::bnq11a::t}
        delmiss {rename ::bnq11a::none {}}
        tonew   {rename ::bnq11a::s ::bnq11new::r; list [namespace exists ::bnq11new] [namespace which -command ::bnq11new::r]}
        delete  {rename ::bnq11b::q {}; namespace which -command ::bnq11b::q}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_e31c0296.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a11_svc template /Common/bnc_a11
LOG(create) BNC|BIGIP-NAME-011|iapp|def|0|
LOG(create) BNC|BIGIP-NAME-011|iapp|move|0|B {}
LOG(create) BNC|BIGIP-NAME-011|iapp|toexist|1|can't rename to "::bnq11a::s": command already exists
LOG(create) BNC|BIGIP-NAME-011|iapp|nosrc|1|can't rename "::bnq11a::none": command doesn't exist
LOG(create) BNC|BIGIP-NAME-011|iapp|delmiss|1|can't delete "::bnq11a::none": command doesn't exist
LOG(create) BNC|BIGIP-NAME-011|iapp|tonew|0|1 ::bnq11new::r
LOG(create) BNC|BIGIP-NAME-011|iapp|delete|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
