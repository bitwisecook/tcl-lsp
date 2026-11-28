# BIGIP-NAME-040: `proc` with a qualified name whose namespace does not exist (iApp implementation)

## Question

Does `proc` refuse to create a command in a missing namespace (it never creates namespaces)?

Selects `NativeNameProtocol::command_publication_slot` (`rust/tcl-syntax/src/naming/native.rs`); definition sites in a missing namespace are diagnosed by the analyser.

Filed under [bigip-name-040](../bigip/questions/bigip-name-040.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a40 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-040
set bnc_obs {
        missing {proc ::bnq40none::p {} {return X}}
        relmiss {proc bnq40none::p {} {return X}}
        created {namespace exists ::bnq40none}
        ok      {namespace eval ::bnq40 {}; proc ::bnq40::p {} {return OK}; ::bnq40::p}
        relok   {proc bnq40::q {} {return REL}; ::bnq40::q}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_b1dee7f6.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a40_svc template /Common/bnc_a40
LOG(create) BNC|BIGIP-NAME-040|iapp|missing|1|can't create procedure "::bnq40none::p": unknown namespace
LOG(create) BNC|BIGIP-NAME-040|iapp|relmiss|1|can't create procedure "bnq40none::p": unknown namespace
LOG(create) BNC|BIGIP-NAME-040|iapp|created|0|0
LOG(create) BNC|BIGIP-NAME-040|iapp|ok|0|OK
LOG(create) BNC|BIGIP-NAME-040|iapp|relok|0|REL
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
