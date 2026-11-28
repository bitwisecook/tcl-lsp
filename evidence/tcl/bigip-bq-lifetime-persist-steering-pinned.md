# Q17: a `persist uie` record created on the second member steers later requests

## Question

plan Q17, persist half (unambiguous variant): round robin restarts at the first member on each TMM, so the previous run could not show steering. Here the first request picks the second member explicitly (`pool … member … 19914`) and creates the `uie` record; later requests only call `persist uie` with the same key. Do they go to :19914 on every TMM?

Filed under [field-lifetimes-keepalive](../bigip/questions/field-lifetimes-keepalive.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
  if {[HTTP::uri] eq "/seed"} { pool /Common/bnc_pool2m member 192.168.9.80 19914 }
  persist uie bnqk17p 120
}
when LB_SELECTED { log local0. "BNC17q|tmm[TMM::cmp_unit]|[HTTP::uri]|[LB::server port]|lookup=[persist lookup uie bnqk17p]" }
when HTTP_RESPONSE { log local0. "BNC17q|resp|lookup=[persist lookup uie bnqk17p]" }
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
TRAFFIC rc=0 $ curl -s -m3 http://192.168.9.24:19912/seed | cut -c1-16
backend:19914 /s
TRAFFIC rc=0 $ for i in 1 2 3 4 5 6 7 8; do curl -s -m3 http://192.168.9.24:19912/after$i | cut -c1-16; done
backend /after1⟦SPACE⟧
backend /after2⟦SPACE⟧
backend /after3⟦SPACE⟧
backend /after4⟦SPACE⟧
backend /after5⟦SPACE⟧
backend /after6⟦SPACE⟧
backend /after7⟦SPACE⟧
backend /after8⟦SPACE⟧
LOG tmm2[4293] BNC17q|tmm2|/seed|19914|lookup=
LOG tmm2[4293] BNC17q|resp|lookup=
LOG tmm3[4293] BNC17q|tmm3|/after1|19913|lookup=
LOG tmm3[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm1[4293] BNC17q|tmm1|/after2|19913|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm1[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm1[4293] BNC17q|tmm1|/after3|19913|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm1[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm[4293] BNC17q|tmm0|/after4|19913|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm1[4293] BNC17q|tmm1|/after5|19913|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm1[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm[4293] BNC17q|tmm0|/after6|19913|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm[4293] BNC17q|tmm0|/after7|19913|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm3[4293] BNC17q|tmm3|/after8|19913|lookup=/Common/bnc_pool2m 192.168.9.80 19913
LOG tmm3[4293] BNC17q|resp|lookup=/Common/bnc_pool2m 192.168.9.80 19913
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
