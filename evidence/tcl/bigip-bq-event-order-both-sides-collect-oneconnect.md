# Event order for two keep-alive POSTs with `HTTP::collect`, OneConnect

## Question

plan Q13: in what order do the client- and server-side events fire for two keep-alive HTTP/1.1 requests on one client connection, with `HTTP::collect` on both sides, with the `oneconnect` profile? Each handler logs a per-connection sequence number. The answer feeds the event-order model in the registry and `explain_flow`.

Filed under [both-leg-event-order](../bigip/questions/both-leg-event-order.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} oneconnect {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when CLIENT_ACCEPTED { set bnq13n 0; incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|CLIENT_ACCEPTED" }
when HTTP_REQUEST { incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|HTTP_REQUEST"; if {[HTTP::method] eq "POST"} { HTTP::collect [HTTP::header Content-Length] } }
when HTTP_REQUEST_DATA { incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|HTTP_REQUEST_DATA"; HTTP::release }
when LB_SELECTED { incr bnq13n; log local0. "BNC13t|server|$bnq13n|LB_SELECTED" }
when SERVER_CONNECTED { incr bnq13n; log local0. "BNC13t|server|$bnq13n|SERVER_CONNECTED" }
when HTTP_REQUEST_SEND { incr bnq13n; log local0. "BNC13t|server|$bnq13n|HTTP_REQUEST_SEND" }
when HTTP_RESPONSE { incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|HTTP_RESPONSE"; HTTP::collect [HTTP::header Content-Length] }
when HTTP_RESPONSE_DATA { incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|HTTP_RESPONSE_DATA"; HTTP::release }
when HTTP_RESPONSE_RELEASE { incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|HTTP_RESPONSE_RELEASE" }
when SERVER_CLOSED { incr bnq13n; log local0. "BNC13t|server|$bnq13n|SERVER_CLOSED" }
when CLIENT_CLOSED { incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|CLIENT_CLOSED" }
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
TRAFFIC rc=0 $ curl -sS -m8 -w ' HTTP=%{http_code}\n' -d bodyone http://192.168.9.24:19912/one --next -d bodytwo http://192.168.9.24:19912/two
backend /one body=bodyone
 HTTP=200
backend /two body=bodytwo
LOG tmm1[3744] BNC13t|192.168.9.80:33372|1|CLIENT_ACCEPTED
LOG tmm1[3744] BNC13t|192.168.9.80:33372|2|HTTP_REQUEST
LOG tmm1[3744] BNC13t|192.168.9.80:33372|3|HTTP_REQUEST_DATA
LOG tmm1[3744] BNC13t|server|4|LB_SELECTED
LOG tmm1[3744] BNC13t|server|5|SERVER_CONNECTED
LOG tmm1[3744] BNC13t|server|6|HTTP_REQUEST_SEND
LOG tmm1[3744] BNC13t|192.168.9.80:33372|7|HTTP_RESPONSE
LOG tmm1[3744] BNC13t|192.168.9.80:33372|8|HTTP_RESPONSE_DATA
LOG tmm1[3744] BNC13t|192.168.9.80:33372|9|HTTP_RESPONSE_RELEASE
LOG tmm1[3744] BNC13t|192.168.9.80:33372|10|HTTP_REQUEST
LOG tmm1[3744] BNC13t|192.168.9.80:33372|11|HTTP_REQUEST_DATA
LOG tmm1[3744] BNC13t|server|12|LB_SELECTED
LOG tmm1[3744] BNC13t|server|13|HTTP_REQUEST_SEND
LOG tmm1[3744] BNC13t|192.168.9.80:33372|14|HTTP_RESPONSE
LOG tmm1[3744] BNC13t|192.168.9.80:33372|15|HTTP_RESPONSE_DATA
LOG tmm1[3744] BNC13t|192.168.9.80:33372|16|HTTP_RESPONSE_RELEASE
LOG tmm1[3744] BNC13t|192.168.9.80:33372|17|CLIENT_CLOSED
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
