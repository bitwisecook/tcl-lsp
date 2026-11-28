# BIGIP-NAME-048: Is `static` a Tcl namespace? (TMM `RULE_INIT`)

## Question

Is `static::x` a variable in a real namespace `::static`: does `namespace exists ::static` hold, do `::static::x` and `static::x` name the same cell, and is it visible to `info vars` and `namespace which`?

The simulator stores `static::` cells through namespace machinery (`AuthoredTmmStaticPolicy` in `rust/tcl-runtime-api/src/authored_tmm.rs`, `rust/tcl-vm/src/interp/authored_tmm_static.rs`), and `ObservedBigIpNamePolicy` refuses every qualified name including `static::x`. Whether TMM treats `static` as an ordinary namespace is not measured.

Filed under [bigip-name-048](../bigip/questions/bigip-name-048.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r48 {
when RULE_INIT {
    set static::bnq48 INIT
    set bnc_id BIGIP-NAME-048
    set bnc_obs {
        nsex  {list [namespace exists ::static] [namespace exists static] [expr {[lsearch -exact [namespace children ::] ::static] >= 0}]}
        exist {list [info exists static::bnq48] [info exists ::static::bnq48] [info exists :::static::bnq48]}
        read  {list [catch {set ::static::bnq48} a] $a}
        vars  {list [info vars ::static::bnq48*] [info vars static::bnq48*] [namespace which -variable static::bnq48]}
        write {set ::static::bnq48w ABS; list [info exists static::bnq48w] [set static::bnq48w]}
        link  {proc ::bnq48p {} {global static::bnq48; return $bnq48}; ::bnq48p}
        other {namespace eval ::bnq48ns {list [info exists static::bnq48] [catch {set static::bnq48} m] $m}}
        clean {unset static::bnq48; catch {unset static::bnq48w}; info exists static::bnq48}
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
LOG BNC|BIGIP-NAME-048|tmm0|clean|0|0
LOG BNC|BIGIP-NAME-048|tmm0|exist|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm0|link|0|INIT
LOG BNC|BIGIP-NAME-048|tmm0|nsex|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm0|other|0|1 0 INIT
LOG BNC|BIGIP-NAME-048|tmm0|read|0|0 INIT
LOG BNC|BIGIP-NAME-048|tmm0|vars|0|::static::bnq48 ::static::bnq48 ::static::bnq48
LOG BNC|BIGIP-NAME-048|tmm0|write|0|1 ABS
LOG BNC|BIGIP-NAME-048|tmm1|clean|0|0
LOG BNC|BIGIP-NAME-048|tmm1|exist|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm1|link|0|INIT
LOG BNC|BIGIP-NAME-048|tmm1|nsex|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm1|other|0|1 0 INIT
LOG BNC|BIGIP-NAME-048|tmm1|read|0|0 INIT
LOG BNC|BIGIP-NAME-048|tmm1|vars|0|::static::bnq48 ::static::bnq48 ::static::bnq48
LOG BNC|BIGIP-NAME-048|tmm1|write|0|1 ABS
LOG BNC|BIGIP-NAME-048|tmm2|clean|0|0
LOG BNC|BIGIP-NAME-048|tmm2|exist|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm2|link|0|INIT
LOG BNC|BIGIP-NAME-048|tmm2|nsex|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm2|other|0|1 0 INIT
LOG BNC|BIGIP-NAME-048|tmm2|read|0|0 INIT
LOG BNC|BIGIP-NAME-048|tmm2|vars|0|::static::bnq48 ::static::bnq48 ::static::bnq48
LOG BNC|BIGIP-NAME-048|tmm2|write|0|1 ABS
LOG BNC|BIGIP-NAME-048|tmm3|clean|0|0
LOG BNC|BIGIP-NAME-048|tmm3|exist|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm3|link|0|INIT
LOG BNC|BIGIP-NAME-048|tmm3|nsex|0|1 1 1
LOG BNC|BIGIP-NAME-048|tmm3|other|0|1 0 INIT
LOG BNC|BIGIP-NAME-048|tmm3|read|0|0 INIT
LOG BNC|BIGIP-NAME-048|tmm3|vars|0|::static::bnq48 ::static::bnq48 ::static::bnq48
LOG BNC|BIGIP-NAME-048|tmm3|write|0|1 ABS
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
