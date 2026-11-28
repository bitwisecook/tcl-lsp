# What `return` ends in a handler

## Question

plan Q33 and bigip-name-checks item 37: does `return` end only its own handler, so that a later handler of the same rule and handlers of other rules still run and the request is still load balanced?

Filed under [hud-return-and-respond](../bigip/questions/hud-return-and-respond.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The case was repeated 1 time(s) before this run because the server-side connection to the pool member failed in the infrastructure (`RST sent from 192.168.9.24:32925 to 192.168.9.80:19913, [0x313fa11:14753] TCP retransmit timeout`); the earlier attempts are not results.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST priority 100 { log local0. "BNC37|a1"; return; log local0. "BNC37|a2" }
when HTTP_REQUEST priority 200 { log local0. "BNC37|a3" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST priority 300 { log local0. "BNC37|b" }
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
backend /x Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG tmm3[3744] BNC37|a1
LOG tmm3[3744] BNC37|a3
LOG tmm3[3744] BNC37|b
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
