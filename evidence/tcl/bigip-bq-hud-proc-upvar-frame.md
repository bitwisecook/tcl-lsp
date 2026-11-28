# Which frame a called proc's `upvar 1` reaches

## Question

plan Q34 and bigip-name-checks item 40: does `upvar 1` in a proc `call`ed from an event handler reach the handler's (connection) variables, does a proc local vanish on return, what `info level` does the proc see, and where does the same call from `RULE_INIT` write?

Filed under [proc-upvar-frame](../bigip/questions/proc-upvar-frame.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc bnq40p {} { upvar 1 bnq40v v; set v set-by-proc; set bnq40local 1; return [info level] }
when RULE_INIT { call bnq40p }
when CLIENT_ACCEPTED { log local0. "BNC40|ca|[info exists bnq40v]|[info exists ::bnq40v]" }
when HTTP_REQUEST { set lvl [call bnq40p]; log local0. "BNC40|req|$bnq40v|[info exists bnq40local]|$lvl" }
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
LOG tmm[3744] BNC40|ca|0|1
LOG tmm[3744] BNC40|req|set-by-proc|0|3
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
