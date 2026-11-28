# `HTTP::header` pseudo-header over HTTP/1: resp-R

## Question

Owner's recollection (2026-11-28): `HTTP::header :S`, undocumented, relates to the HTTP/1 start line. Which pseudo-header names does `HTTP::header` accept over HTTP/1 (request and response), what does each do, and can they be read back? The LSP needs this to stop flagging these names as typos and to model the start-line rewrite.

Filed under [http-header-pseudo-names](../bigip/questions/http-header-pseudo-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The client is curl over HTTP/1.1; the pool member is the lab's Python echo server, which returns the path it received. The release event logs the getters after the change.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_RESPONSE { set c [catch {HTTP::header replace :R {Gone Fishing}} r]; log local0. "BNChs4|resp-R|replace=$c:$r|value=[HTTP::header value :R]|exists=[HTTP::header exists :R]|getters=[HTTP::status] [HTTP::version]|names=[HTTP::header names]" }
when HTTP_RESPONSE_RELEASE { log local0. "BNChs4|resp-R|release|getters=[HTTP::status] [HTTP::version]|names=[HTTP::header names]" }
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
TRAFFIC rc=0 $ curl -sS -m5 -i -H 'Host: hs.example' http://192.168.9.24:19912/orig?x=1 | tr -d '\r' | head -4
HTTP/1.1 200 OK
Server: BaseHTTP/0.6 Python/3.14.4
Date: Sat, 28 Nov 2026 20:05:33 GMT
Content-Length: 68
LOG tmm1[28937] BNChs4|resp-R|replace=1:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header replace :R {Gone Fishing}"|value=|exists=0|getters=200 1.1|names=Server Date Content-Length
LOG tmm1[28937] BNChs4|resp-R|release|getters=200 1.1|names=Server Date Content-Length
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
