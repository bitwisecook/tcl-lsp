# Q13: when `SERVER_CLOSED` fires under OneConnect

## Question

plan Q13: with OneConnect the server-side connection outlives the client connection; when does `SERVER_CLOSED` fire? The server side uses a TCP profile with a 5 s idle timeout so the run can observe it.

Filed under [both-leg-event-order](../bigip/questions/both-leg-event-order.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp { context clientside } bnc_tcp5 { context serverside } http {} oneconnect {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Profiles: `tcp` (client side), `bnc_tcp5` (server side, `defaults-from tcp`, `idle-timeout 5`, created in the same merge), `http`, `oneconnect`. The driver waited 20 s after the traffic.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when CLIENT_ACCEPTED { log local0. "BNC13s|client-accepted|[clock seconds]" }
when SERVER_CONNECTED { log local0. "BNC13s|server-connected|[clock seconds]" }
when CLIENT_CLOSED { log local0. "BNC13s|client-closed|[clock seconds]" }
when SERVER_CLOSED { log local0. "BNC13s|server-closed|[clock seconds]" }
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/one http://192.168.9.24:19912/two
backend /one Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
backend /two Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG tmm1[3928] BNC13s|client-accepted|1795876677
LOG tmm1[3928] BNC13s|server-connected|1795876677
LOG tmm1[3928] BNC13s|client-closed|1795876677
LOG tmm1[3928] BNC13s|server-closed|1795876686
RST RST sent from 192.168.9.24:14823 to 192.168.9.80:19913, [0x31966cb:746] Flow expired (sweeper) (idle timeout)
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
