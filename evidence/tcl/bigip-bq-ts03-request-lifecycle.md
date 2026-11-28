# TS-03: `reject`, `HTTP::respond` then `pool`, and plain `pool`

## Question

bigip-name-checks section 6 item 21 (TS-03), tests `live_session_drives_the_request_lifecycle` and others: `/r` should reset, `/h` answer 200 `ok` with the `pool` after it having no effect, `/x` be balanced to the pool.

Filed under [hud-return-and-respond](../bigip/questions/hud-return-and-respond.md), [ts03-request-lifecycle](../bigip/questions/ts03-request-lifecycle.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

`api_pool` of the check is `/Common/bnc_pool` here; each request is its own connection.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { if {[HTTP::uri] eq "/r"} { reject } elseif {[HTTP::uri] eq "/h"} { HTTP::respond 200 content ok; pool /Common/bnc_pool; log local0. "BNCts03|h|after-pool" } else { pool /Common/bnc_pool } }
when HTTP_REQUEST_SEND { log local0. "BNCts03|send|[clientside {HTTP::uri}]|[LB::server pool]" }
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
TRAFFIC rc=56 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/r
 HTTP=000
curl: (56) Recv failure: Connection reset by peer
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/h
ok HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
backend /x Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG tmm2[3744] BNCts03|h|after-pool
LOG tmm2[3744] BNCts03|send|/x|/Common/bnc_pool
RST RST sent from 192.168.9.24:19912 to 192.168.9.80:41956, [0x31a47e2:6714] iRule execution (reject command)
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
