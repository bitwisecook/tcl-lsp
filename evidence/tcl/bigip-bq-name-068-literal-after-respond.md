# BIGIP-NAME-068: literal `HTTP::header NAME VALUE` after `HTTP::respond`

## Question

bigip-name-checks BIGIP-NAME-068 and section 6 item 9: does TMM accept `HTTP::header NAME VALUE` (first word a header name, not a subcommand), and as what: a read, an insert, or an error? Is it refused at load or at run time, and does it raise after `HTTP::respond`? `irules_checks::tests::irule1201_http_after_respond_fires` waits on this; the registry describes no such form.

Filed under [http-header-name-value-form](../bigip/questions/http-header-name-value-form.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

A `log` line was added after the statement so a run is visible.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { HTTP::respond 200 content ok; HTTP::header Cache-Control no-cache; log local0. "BNC68|lit2|reached" }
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
TCLERR TCL error: /Common/bnc_ra <HTTP_REQUEST> - Can't call after responding - ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header Cache-Control no-cache"
RST RST sent from 192.168.9.24:19912 to 192.168.9.80:55504, [0x319692f:1871] iRule execution error
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
