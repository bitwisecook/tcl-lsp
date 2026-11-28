# TS-06: `priority`/`timing` modifiers and a computed command head

## Question

bigip-name-checks section 6 item 24 (TS-06): are `priority` and `timing` loader modifiers (not events), are the registered events exactly the `when` events, and is a computed command head accepted at load and failing at run time?

Filed under [ts06-loader-modifiers](../bigip/questions/ts06-loader-modifiers.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST priority 100 timing off { log local0. "BNCts06|req" }
when CLIENT_ACCEPTED { set h bnq_ts06_no_such_command; set c [catch {$h arg} r]; log local0. "BNCts06|computed|$c|$r" }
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
LOG tmm1[3744] BNCts06|computed|1|invalid command name "bnq_ts06_no_such_command"
LOG tmm1[3744] BNCts06|req
APPLIANCE $ tmsh -q list ltm rule /Common/bnc_ra events
01020036:3: The requested iRule (events) was not found.
APPLIANCE $ tmsh -q show ltm rule /Common/bnc_ra field-fmt | grep -E 'event-type|ltm rule-event'
ltm rule-event bnc_ra:CLIENT_ACCEPTED {
    event-type CLIENT_ACCEPTED
ltm rule-event bnc_ra:HTTP_REQUEST {
    event-type HTTP_REQUEST
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
