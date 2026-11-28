# Q17: does a `persist uie` record steer later requests with two pool members?

## Question

plan Q17, persist half: with two pool members and round robin, does `persist uie K` on every request send repeated requests to one member, and does a request without the `persist` call (on a new connection) follow round robin? Keep-alive requests on one connection are also sent with and without the call on the second.

Filed under [field-lifetimes-keepalive](../bigip/questions/field-lifetimes-keepalive.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { if {[HTTP::uri] starts_with "/p"} { persist uie bnqk17s 60 } }
when LB_SELECTED { log local0. "BNC17s|[HTTP::uri]|[LB::server port]" }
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
TRAFFIC rc=0 $ for i in 1 2 3 4 5 6; do curl -s -m3 http://192.168.9.24:19912/p$i | cut -c1-14; done
backend /p1 Ho
backend /p2 Ho
backend /p3 Ho
backend /p4 Ho
backend /p5 Ho
backend /p6 Ho
TRAFFIC rc=0 $ for i in 1 2 3 4; do curl -s -m3 http://192.168.9.24:19912/n$i | cut -c1-14; done
backend:19914⟦SPACE⟧
backend /n2 Ho
backend /n3 Ho
backend /n4 Ho
TRAFFIC rc=0 $ curl -s -m3 http://192.168.9.24:19912/p-keep http://192.168.9.24:19912/n-keep | cut -c1-14
backend /p-kee
backend /n-kee
LOG tmm[4293] BNC17s|/p1|19913
LOG tmm[4293] BNC17s|/p2|19913
LOG tmm3[4293] BNC17s|/p3|19913
LOG tmm2[4293] BNC17s|/p4|19913
LOG tmm2[4293] BNC17s|/p5|19913
LOG tmm[4293] BNC17s|/p6|19913
LOG tmm[4293] BNC17s|/n1|19914
LOG tmm3[4293] BNC17s|/n2|19913
LOG tmm2[4293] BNC17s|/n3|19913
LOG tmm[4293] BNC17s|/n4|19913
LOG tmm1[4293] BNC17s|/p-keep|19913
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
