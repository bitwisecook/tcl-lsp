# `event disable` in one rule, a second rule on the same event

## Question

bigip-name-checks section 6 item 31 and plan Q16/Q31: what does `event … disable` touch? The registry records its side effects as `Unknown`; if every connection completes and only the named events stop firing, the effect is event control and gets its own target.

Filed under [hud-event-disable-scope](../bigip/questions/hud-event-disable-scope.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { event disable; log local0. "BNC31|after" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST priority 600 { log local0. "BNC31|second" }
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
LOG tmm1[3744] BNC31|after
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
