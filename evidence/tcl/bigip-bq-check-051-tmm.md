# BIGIP-NAME-051: `namespace eval` plus `set` from an event frame (TMM `RULE_INIT`)

## Question

When evaluated from an event body (not through `uplevel #0`), does an unqualified `set` of a new variable inside `namespace eval` create a namespace variable?

Tcl 8.4 creates the variable in the namespace (`variable_resolution_vectors.txt`, creation rows). An earlier TMM measurement did not find it there; the cause is not identified, and the naming layer currently has no TMM rule for it.

Filed under [namespace-eval-set-from-event](../bigip/questions/namespace-eval-set-from-event.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r51 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-051
    set bnc_obs {
        confound {list [info exists ::bnq51v] [info exists bnq51v] [info exists ::prefix] [info exists prefix]}
        create   {namespace eval ::bnq51 {set bnq51v 1}; list [info exists ::bnq51::bnq51v] [info exists ::bnq51v] [info exists bnq51v]}
        declared {namespace eval ::bnq51 {variable bnq51w 1}; list [info exists ::bnq51::bnq51w] [info exists bnq51w]}
        reread   {namespace eval ::bnq51 {list [info exists bnq51v] [catch {set bnq51v} m] $m}}
        clean    {catch {unset bnq51v}; catch {unset ::bnq51v}; list}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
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
LOG BNC|BIGIP-NAME-051|tmm0|clean|0|
LOG BNC|BIGIP-NAME-051|tmm0|confound|0|0 0 0 0
LOG BNC|BIGIP-NAME-051|tmm0|create|0|1 0 0
LOG BNC|BIGIP-NAME-051|tmm0|declared|0|1 0
LOG BNC|BIGIP-NAME-051|tmm0|reread|0|1 0 1
LOG BNC|BIGIP-NAME-051|tmm1|clean|0|
LOG BNC|BIGIP-NAME-051|tmm1|confound|0|0 0 0 0
LOG BNC|BIGIP-NAME-051|tmm1|create|0|1 0 0
LOG BNC|BIGIP-NAME-051|tmm1|declared|0|1 0
LOG BNC|BIGIP-NAME-051|tmm1|reread|0|1 0 1
LOG BNC|BIGIP-NAME-051|tmm2|clean|0|
LOG BNC|BIGIP-NAME-051|tmm2|confound|0|0 0 0 0
LOG BNC|BIGIP-NAME-051|tmm2|create|0|1 0 0
LOG BNC|BIGIP-NAME-051|tmm2|declared|0|1 0
LOG BNC|BIGIP-NAME-051|tmm2|reread|0|1 0 1
LOG BNC|BIGIP-NAME-051|tmm3|clean|0|
LOG BNC|BIGIP-NAME-051|tmm3|confound|0|0 0 0 0
LOG BNC|BIGIP-NAME-051|tmm3|create|0|1 0 0
LOG BNC|BIGIP-NAME-051|tmm3|declared|0|1 0
LOG BNC|BIGIP-NAME-051|tmm3|reread|0|1 0 1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
