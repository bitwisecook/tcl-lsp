# TS-01: per-TMM state with the rule CMP-eligible

## Question

bigip-name-checks section 6 item 19 (TS-01): the same questions with the rule kept CMP-eligible, so connections spread over the TMMs, and with each connection held open for 0.5 s before its request so the `after 100` callback can run.

Filed under [ts01-per-tmm-state](../bigip/questions/ts01-per-tmm-state.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Variant of the check's rule without the `set ::g` global write, which demoted the first run to one TMM. `VERSION` is `v1`, then `v2` after the re-save. Each of the 12 connections per phase is opened with `nc`, waits 0.5 s, then sends one request.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT { set static::n 1; log local0. "BNCts01b|init|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" }
when CLIENT_ACCEPTED { incr static::n; log local0. "BNCts01b|conn|tmm=[TMM::cmp_unit]|n=$static::n|VERSION"
    after 100 { log local0. "BNCts01b|later|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" } }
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
LOAD rc=0
TRAFFIC rc=0 $ for i in $(seq 1 12); do (sleep 0.5; printf 'GET /c HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n') | nc -w3 192.168.9.24 19912 | head -1 | tr -d '\r'; done
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
TRAFFIC rc=0 $ for i in $(seq 1 12); do (sleep 0.5; printf 'GET /c HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n') | nc -w3 192.168.9.24 19912 | head -1 | tr -d '\r'; done
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
HTTP/1.1 200 OK
LOG tmm3[3744] BNCts01b|init|tmm=3|n=1|v1
LOG tmm1[3744] BNCts01b|init|tmm=1|n=1|v1
LOG tmm[3744] BNCts01b|init|tmm=0|n=1|v1
LOG tmm2[3744] BNCts01b|init|tmm=2|n=1|v1
LOG tmm[3744] BNCts01b|conn|tmm=0|n=2|v1
LOG tmm[3744] BNCts01b|later|tmm=0|n=2|v1
LOG tmm1[3744] BNCts01b|conn|tmm=1|n=2|v1
LOG tmm1[3744] BNCts01b|later|tmm=1|n=2|v1
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=2|v1
LOG tmm2[3744] BNCts01b|later|tmm=2|n=2|v1
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=3|v1
LOG tmm2[3744] BNCts01b|later|tmm=2|n=3|v1
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=2|v1
LOG tmm3[3744] BNCts01b|later|tmm=3|n=2|v1
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=3|v1
LOG tmm3[3744] BNCts01b|later|tmm=3|n=3|v1
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=4|v1
LOG tmm3[3744] BNCts01b|later|tmm=3|n=4|v1
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=5|v1
LOG tmm3[3744] BNCts01b|later|tmm=3|n=5|v1
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=4|v1
LOG tmm2[3744] BNCts01b|later|tmm=2|n=4|v1
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=5|v1
LOG tmm2[3744] BNCts01b|later|tmm=2|n=5|v1
LOG tmm1[3744] BNCts01b|conn|tmm=1|n=3|v1
LOG tmm1[3744] BNCts01b|later|tmm=1|n=3|v1
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=6|v1
LOG tmm3[3744] BNCts01b|later|tmm=3|n=6|v1
LOG tmm1[3744] BNCts01b|init|tmm=1|n=1|v2
LOG tmm3[3744] BNCts01b|init|tmm=3|n=1|v2
LOG tmm2[3744] BNCts01b|init|tmm=2|n=1|v2
LOG tmm[3744] BNCts01b|init|tmm=0|n=1|v2
LOG tmm1[3744] BNCts01b|conn|tmm=1|n=2|v2
LOG tmm1[3744] BNCts01b|later|tmm=1|n=2|v2
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=2|v2
LOG tmm2[3744] BNCts01b|later|tmm=2|n=2|v2
LOG tmm1[3744] BNCts01b|conn|tmm=1|n=3|v2
LOG tmm1[3744] BNCts01b|later|tmm=1|n=3|v2
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=2|v2
LOG tmm3[3744] BNCts01b|later|tmm=3|n=2|v2
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=3|v2
LOG tmm3[3744] BNCts01b|later|tmm=3|n=3|v2
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=4|v2
LOG tmm3[3744] BNCts01b|later|tmm=3|n=4|v2
LOG tmm[3744] BNCts01b|conn|tmm=0|n=2|v2
LOG tmm[3744] BNCts01b|later|tmm=0|n=2|v2
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=3|v2
LOG tmm2[3744] BNCts01b|later|tmm=2|n=3|v2
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=4|v2
LOG tmm2[3744] BNCts01b|later|tmm=2|n=4|v2
LOG tmm1[3744] BNCts01b|conn|tmm=1|n=4|v2
LOG tmm1[3744] BNCts01b|later|tmm=1|n=4|v2
LOG tmm2[3744] BNCts01b|conn|tmm=2|n=5|v2
LOG tmm2[3744] BNCts01b|later|tmm=2|n=5|v2
LOG tmm3[3744] BNCts01b|conn|tmm=3|n=5|v2
LOG tmm3[3744] BNCts01b|later|tmm=3|n=5|v2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
