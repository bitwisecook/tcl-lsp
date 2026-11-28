# `discard` in `HTTP_RESPONSE`

## Question

plan Q16 follow-up: what does `discard` do in a server-side event? Each rule logs the later handlers; the client outcome and reset cause show what ended.

Filed under [drop-discard-reject-scope](../bigip/questions/drop-discard-reject-scope.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The case was repeated 6 time(s) before this run because the server-side connection to the pool member failed in the infrastructure (`RST sent from 192.168.9.24:64593 to 192.168.9.80:19913, [0x318a366:2750] No local listener`); the earlier attempts are not results.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_RESPONSE priority 100 { log local0. "BNCss|discard|HTTP_RESPONSE|a1"; discard; log local0. "BNCss|discard|HTTP_RESPONSE|a2" }
when HTTP_RESPONSE priority 200 { log local0. "BNCss|discard|HTTP_RESPONSE|a3" }
when HTTP_RESPONSE_RELEASE { log local0. "BNCss|discard|HTTP_RESPONSE|release" }
when SERVER_CLOSED { log local0. "BNCss|discard|HTTP_RESPONSE|server-closed" }
when CLIENT_CLOSED { log local0. "BNCss|discard|HTTP_RESPONSE|client-closed" }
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
TRAFFIC rc=28 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
 HTTP=000
curl: (28) Operation timed out after 5002 milliseconds with 0 bytes received
LOG tmm[4293] BNCss|discard|HTTP_RESPONSE|a1
LOG tmm[4293] BNCss|discard|HTTP_RESPONSE|a2
LOG tmm[4293] BNCss|discard|HTTP_RESPONSE|a3
LOG tmm[4293] BNCss|discard|HTTP_RESPONSE|server-closed
LOG tmm[4293] BNCss|discard|HTTP_RESPONSE|client-closed
RST RST sent from 192.168.9.24:30766 to 192.168.9.80:19913, [0x318a366:2750] No local listener
RST RST sent from 192.168.9.24:19912 to 192.168.9.80:50968, [0x318a366:2750] No flow found for ACK
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
