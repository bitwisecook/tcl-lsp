# BIGIP-NAME-013: Alias record after `rename` (TMM `RULE_INIT`)

## Question

After an alias command is renamed, does `interp alias {} <old name>` still describe it, and does the renamed command keep its fixed arguments?

`NativeNameProjection::alias_registration_replacement_key` and `alias_registration_key` (`rust/tcl-syntax/src/naming/native.rs`) keep 8.4's alias-record coordinate separate from the command's current slot.

Filed under [bigip-name-013](../bigip/questions/bigip-name-013.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r13 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-013
    set bnc_obs {
        def  {namespace eval ::bnq13 {}; proc ::bnq13::t {a b} {list $a $b}; interp alias {} ::bnq13::a {} ::bnq13::t {a b}; rename ::bnq13::a ::bnq13::r; list}
        old  {interp alias {} ::bnq13::a}
        call {::bnq13::r {c d}}
        new  {list [catch {interp alias {} ::bnq13::r} m] $m}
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
LOG BNC|BIGIP-NAME-013|tmm0|call|0|{a b} {c d}
LOG BNC|BIGIP-NAME-013|tmm0|def|0|
LOG BNC|BIGIP-NAME-013|tmm0|new|0|0 {}
LOG BNC|BIGIP-NAME-013|tmm0|old|0|::bnq13::t {a b}
LOG BNC|BIGIP-NAME-013|tmm1|call|0|{a b} {c d}
LOG BNC|BIGIP-NAME-013|tmm1|def|0|
LOG BNC|BIGIP-NAME-013|tmm1|new|0|0 {}
LOG BNC|BIGIP-NAME-013|tmm1|old|0|::bnq13::t {a b}
LOG BNC|BIGIP-NAME-013|tmm2|call|0|{a b} {c d}
LOG BNC|BIGIP-NAME-013|tmm2|def|0|
LOG BNC|BIGIP-NAME-013|tmm2|new|0|0 {}
LOG BNC|BIGIP-NAME-013|tmm2|old|0|::bnq13::t {a b}
LOG BNC|BIGIP-NAME-013|tmm3|call|0|{a b} {c d}
LOG BNC|BIGIP-NAME-013|tmm3|def|0|
LOG BNC|BIGIP-NAME-013|tmm3|new|0|0 {}
LOG BNC|BIGIP-NAME-013|tmm3|old|0|::bnq13::t {a b}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
