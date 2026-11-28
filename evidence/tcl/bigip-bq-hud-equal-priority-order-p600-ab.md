# Equal-priority handlers in two rules: priority 600, rule list `ra rb`

## Question

plan Q31 and bigip-name-checks item 34: with two iRules on one virtual server, in what order do equal-priority handlers for the same event run? F5 documents rule-list order; `tcl_bigip::hud_chain`, the `irule-hud` skill and `tcl-irule-test`'s `fire_event` need to know whether the tie-break is the virtual server's rule list or load order.

Filed under [hud-event-disable-scope](../bigip/questions/hud-event-disable-scope.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order `/Common/bnc_ra /Common/bnc_rb`. Everything was deleted afterwards and proved absent; the configuration was never saved.

Both rules are always loaded in the order `bnc_ra`, `bnc_rb`; only the virtual server's rule list changes.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST priority 600 { log local0. "BNC34|a" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST priority 600 { log local0. "BNC34|b" }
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
LOG tmm1[3744] BNC34|a
LOG tmm1[3744] BNC34|b
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
