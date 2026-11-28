# BIGIP-NAME-051: `namespace eval` plus `set` from `HTTP_REQUEST`

## Question

bigip-name-checks BIGIP-NAME-051 and section 6 item 5: when evaluated from an event body (not through `uplevel #0`), does an unqualified `set` of a new variable inside `namespace eval` create a namespace variable? Tcl 8.4 creates it in the namespace; an earlier TMM measurement did not find it there. The `confound` line tests whether a pre-existing global explains that.

Filed under [namespace-eval-set-from-event](../bigip/questions/namespace-eval-set-from-event.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The §2.1 frame-mode traffic variant: the same observations in `HTTP_REQUEST`, answered by `HTTP::respond`.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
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
    HTTP::respond 200 content BNC51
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
VIRTUAL rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
BNC51 HTTP=200
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|confound|0|0 0 0 0
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|create|0|1 0 0
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|declared|0|1 0
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|reread|0|1 0 1
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|vars|0|{::bnq51::bnq51v ::bnq51::bnq51w} ::bnq51 3
LOG tmm1[3744] BNC|BIGIP-NAME-051|tmm1|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
