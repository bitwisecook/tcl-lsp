# `reject` in `HTTP_REQUEST`, with later handlers

## Question

plan Q16: what does `reject` in `HTTP_REQUEST` end? Which later handlers (same rule, other rule, `HTTP_RESPONSE`, `CLIENT_CLOSED`) run, and what does the client see? The registry says `DropsConnection` for `discard`, while the simulator keeps the connection open.

Filed under [drop-discard-reject-scope](../bigip/questions/drop-discard-reject-scope.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST priority 100 { log local0. "BNC16|reject|a1"; reject; log local0. "BNC16|reject|a2" }
when HTTP_REQUEST priority 200 { log local0. "BNC16|reject|a3" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST priority 300 { log local0. "BNC16|reject|b" }
when HTTP_RESPONSE { log local0. "BNC16|reject|resp" }
when CLIENT_CLOSED { log local0. "BNC16|reject|closed" }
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
TRAFFIC rc=56 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
 HTTP=000
curl: (56) Recv failure: Connection reset by peer
LOG tmm[3744] BNC16|reject|a1
LOG tmm[3744] BNC16|reject|a2
LOG tmm[3744] BNC16|reject|a3
LOG tmm[3744] BNC16|reject|b
LOG tmm[3744] BNC16|reject|closed
RST RST sent from 192.168.9.24:19912 to 192.168.9.80:36024, [0x31a47e2:6714] iRule execution (reject command)
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
