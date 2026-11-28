# BIGIP-NAME-040: `proc` with a qualified name whose namespace does not exist (TMM `RULE_INIT`)

## Question

Does `proc` refuse to create a command in a missing namespace (it never creates namespaces)?

Selects `NativeNameProtocol::command_publication_slot` (`rust/tcl-syntax/src/naming/native.rs`); definition sites in a missing namespace are diagnosed by the analyser.

Filed under [bigip-name-040](../bigip/questions/bigip-name-040.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r40 {
when RULE_INIT {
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
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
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
LOG BNC|BIGIP-NAME-040|tmm0|created|0|0
LOG BNC|BIGIP-NAME-040|tmm0|missing|1|can't create procedure "::bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm0|ok|0|OK
LOG BNC|BIGIP-NAME-040|tmm0|relmiss|1|can't create procedure "bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm0|relok|0|REL
LOG BNC|BIGIP-NAME-040|tmm1|created|0|0
LOG BNC|BIGIP-NAME-040|tmm1|missing|1|can't create procedure "::bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm1|ok|0|OK
LOG BNC|BIGIP-NAME-040|tmm1|relmiss|1|can't create procedure "bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm1|relok|0|REL
LOG BNC|BIGIP-NAME-040|tmm2|created|0|0
LOG BNC|BIGIP-NAME-040|tmm2|missing|1|can't create procedure "::bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm2|ok|0|OK
LOG BNC|BIGIP-NAME-040|tmm2|relmiss|1|can't create procedure "bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm2|relok|0|REL
LOG BNC|BIGIP-NAME-040|tmm3|created|0|0
LOG BNC|BIGIP-NAME-040|tmm3|missing|1|can't create procedure "::bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm3|ok|0|OK
LOG BNC|BIGIP-NAME-040|tmm3|relmiss|1|can't create procedure "bnq40none::p": unknown namespace
LOG BNC|BIGIP-NAME-040|tmm3|relok|0|REL
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
