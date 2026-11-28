# BIGIP-NAME-051: `namespace eval` plus `set` from `RULE_INIT`

## Question

bigip-name-checks BIGIP-NAME-051 and section 6 item 5: when evaluated from an event body (not through `uplevel #0`), does an unqualified `set` of a new variable inside `namespace eval` create a namespace variable? Tcl 8.4 creates it in the namespace; an earlier TMM measurement did not find it there. The `confound` line tests whether a pre-existing global explains that.

Filed under [namespace-eval-set-from-event](../bigip/questions/namespace-eval-set-from-event.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

`vars` is an extra observation. Each script runs with `eval` in the `RULE_INIT` frame.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
    set bnc_id BIGIP-NAME-051
    set bnc_obs {
        confound {list [info exists ::bnq51v] [info exists bnq51v] [info exists ::prefix] [info exists prefix]}
        create   {namespace eval ::bnq51 {set bnq51v 1}; list [info exists ::bnq51::bnq51v] [info exists ::bnq51v] [info exists bnq51v]}
        declared {namespace eval ::bnq51 {variable bnq51w 1}; list [info exists ::bnq51::bnq51w] [info exists bnq51w]}
        reread   {namespace eval ::bnq51 {list [info exists bnq51v] [catch {set bnq51v} m] $m}}
        vars     {list [info vars ::bnq51::*] [namespace eval ::bnq51 {namespace current}] [namespace eval ::bnq51 {info level}]}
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

### BIG-IP 21.1.0.1 build 0.0.26, TMM

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG tmm[3744] BNC|BIGIP-NAME-051|tmm0|confound|0|0 0 0 0
LOG tmm[3744] BNC|BIGIP-NAME-051|tmm0|create|0|1 0 0
LOG tmm[3744] BNC|BIGIP-NAME-051|tmm0|declared|0|1 0
LOG tmm[3744] BNC|BIGIP-NAME-051|tmm0|reread|0|1 0 1
LOG tmm[3744] BNC|BIGIP-NAME-051|tmm0|vars|0|{::bnq51::bnq51v ::bnq51::bnq51w} ::bnq51 1
LOG tmm[3744] BNC|BIGIP-NAME-051|tmm0|clean|0|
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|confound|0|0 0 0 0
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|create|0|1 0 0
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|declared|0|1 0
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|reread|0|1 0 1
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|vars|0|{::bnq51::bnq51v ::bnq51::bnq51w} ::bnq51 1
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|clean|0|
LOG tmm2[3744] BNC|BIGIP-NAME-051|tmm2|confound|0|0 0 0 0
LOG tmm2[3744] BNC|BIGIP-NAME-051|tmm2|create|0|1 0 0
LOG tmm2[3744] BNC|BIGIP-NAME-051|tmm2|declared|0|1 0
LOG tmm2[3744] BNC|BIGIP-NAME-051|tmm2|reread|0|1 0 1
LOG tmm2[3744] BNC|BIGIP-NAME-051|tmm2|vars|0|{::bnq51::bnq51v ::bnq51::bnq51w} ::bnq51 1
LOG tmm2[3744] BNC|BIGIP-NAME-051|tmm2|clean|0|
LOG tmm3[3744] BNC|BIGIP-NAME-051|tmm3|confound|0|0 0 0 0
LOG tmm3[3744] BNC|BIGIP-NAME-051|tmm3|create|0|1 0 0
LOG tmm3[3744] BNC|BIGIP-NAME-051|tmm3|declared|0|1 0
LOG tmm3[3744] BNC|BIGIP-NAME-051|tmm3|reread|0|1 0 1
LOG tmm3[3744] BNC|BIGIP-NAME-051|tmm3|vars|0|{::bnq51::bnq51v ::bnq51::bnq51w} ::bnq51 1
LOG tmm3[3744] BNC|BIGIP-NAME-051|tmm3|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
