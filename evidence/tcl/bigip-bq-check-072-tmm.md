# BIGIP-NAME-072: A plain variable across the events of one connection, and `global`

## Question

Is a plain variable set in `CLIENT_ACCEPTED` (or `RULE_INIT`) readable in a later `HTTP_REQUEST` of the same connection, and gone on a new connection? Does `global x` in an event link to a variable shared by every connection on the TMM?

IRULE4003 (a variable read in one event and set in another), IRULE5001 (a debug flag set in a setup event is not unset) and IRULE6001 (`global` and `::` names are shared across connections) rest on these, through the connection scope (`rust/tcl-compiler/src/connection_scope.rs`). The test-scrub ledger keeps those tests on this check. Not measured.

Filed under [bigip-name-072](../bigip/questions/bigip-name-072.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r72 {
when CLIENT_ACCEPTED {
    if {![info exists bnq72conn]} { set bnq72conn [TCP::client_port] }
    global bnq72glob
    if {![info exists bnq72glob]} { set bnq72glob 0 }
    incr bnq72glob
}
when HTTP_REQUEST {
    global bnq72glob
    log local0. "BNC|BIGIP-NAME-072|tmm[TMM::cmp_unit]|conn|[info exists bnq72conn]|[expr {[info exists bnq72conn] ? $bnq72conn : {}}]|glob|$bnq72glob"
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
TRAFFIC rc=0 $ curl -sS -m5 -o /dev/null -w '%{http_code} ' http://192.168.9.24:19912/k1 http://192.168.9.24:19912/k2; echo
200 backend /k2 Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
200⟦SPACE⟧
TRAFFIC rc=0 $ curl -sS -m5 -o /dev/null -w '%{http_code}\n' http://192.168.9.24:19912/new
200
LOG BNC|BIGIP-NAME-072|tmm0|conn|1|39284|glob|1
LOG BNC|BIGIP-NAME-072|tmm0|conn|1|39298|glob|2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
