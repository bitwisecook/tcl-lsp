# Item 16: the getter colours and sanitisers the taint checks trust

## Question

bigip-name-checks section 6 item 16: do `HTML::encode`, `URI::encode`/`encode_component`/`escape`, `HTTP::uri`, `HTTP::path` (with and without `-normalized`), `IP::client_addr` and `TCP::client_port` produce the shapes the registry claims (`HTML_ESCAPED`, `URL_ENCODED`, `CRLF_FREE`, `PATH_PREFIXED`, `IP_ADDRESS`, `PORT`)? Does a request target of `//evil.example/x` or `/\evil.example/x` pass through, making `HTTP::redirect [HTTP::uri]` protocol-relative?

Filed under [taint-getter-colours](../bigip/questions/taint-getter-colours.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Raw requests are sent with `nc` so the request target is exactly as written; each is its own connection. Requests with `X-Redirect` run `HTTP::redirect [HTTP::uri]` and the response's `Location` is in the client output. `SSL::sni` and the IPv6/route-domain client are not covered (no client-ssl profile or IPv6 client in this lab).

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
set hx [HTTP::header value X-T]
foreach {l s} [list html {HTML::encode $hx} uenc {URI::encode [HTTP::query]} uencc {URI::encode_component [HTTP::query]} uesc {URI::escape [HTTP::query]} uri {HTTP::uri} path {HTTP::path} pathn {HTTP::path -normalized} cip {IP::client_addr} cport {TCP::client_port}] {
set c [catch {eval $s} v]; binary scan $v H* h; log local0. "BNCi16|[HTTP::request_num]|$l|$c|$v|$h"
}
if {[HTTP::header exists X-Redirect]} { HTTP::redirect [HTTP::uri] }
}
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
TRAFFIC rc=0 $ { printf '%s' 'GET /a%0d%0aX:%20y?q=<b>"&'\''%0d%0a HTTP/1.1'; printf '\r\nHost: h\r\nX-T: <script>"&\047\r\nConnection: close\r\n\r\n'; } | nc -w3 192.168.9.24 19912 | head -12
HTTP/1.1 200 OK
Server: BaseHTTP/0.6 Python/3.14.4
Date: Sat, 28 Nov 2026 12:52:30 GMT
Content-Length: 78

backend /a%0d%0aX:%20y?q=<b>"&'%0d%0a Host=h|X-T=<script>"&'|Connection=close
TRAFFIC rc=0 $ printf 'GET http://h/x HTTP/1.1\r\nHost: h\r\nX-T: <script>"&\047\r\nConnection: close\r\n\r\n' | nc -w3 192.168.9.24 19912 | head -12
HTTP/1.1 200 OK
Server: BaseHTTP/0.6 Python/3.14.4
Date: Sat, 28 Nov 2026 12:52:30 GMT
Content-Length: 59

backend http://h/x Host=h|X-T=<script>"&'|Connection=close
TRAFFIC rc=0 $ printf 'GET * HTTP/1.1\r\nHost: h\r\nX-T: <script>"&\047\r\nConnection: close\r\n\r\n' | nc -w3 192.168.9.24 19912 | head -12
HTTP/1.1 200 OK
Server: BaseHTTP/0.6 Python/3.14.4
Date: Sat, 28 Nov 2026 12:52:30 GMT
Content-Length: 50

backend * Host=h|X-T=<script>"&'|Connection=close
TRAFFIC rc=0 $ printf 'GET //evil.example/x HTTP/1.1\r\nHost: h\r\nX-Redirect: 1\r\nConnection: close\r\n\r\n' | nc -w3 192.168.9.24 19912 | head -8
HTTP/1.0 302 Moved Temporarily
Location: //evil.example/x
Server: BigIP
Connection: close
Content-Length: 0
TRAFFIC rc=0 $ printf 'GET /\\evil.example/x HTTP/1.1\r\nHost: h\r\nX-Redirect: 1\r\nConnection: close\r\n\r\n' | nc -w3 192.168.9.24 19912 | head -8
HTTP/1.0 302 Moved Temporarily
Location: /\evil.example/x
Server: BigIP
Connection: close
Content-Length: 0
LOG tmm1[3744] BNCi16|1|html|1|invalid command name "HTML::encode"|696e76616c696420636f6d6d616e64206e616d65202248544d4c3a3a656e636f646522
LOG tmm1[3744] BNCi16|1|uenc|0|q%3D%3Cb%3E%22%26'%250d%250a|71253344253343622533452532322532362725323530642532353061
LOG tmm1[3744] BNCi16|1|uencc|1|invalid command name "URI::encode_component"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a656e636f64655f636f6d706f6e656e7422
LOG tmm1[3744] BNCi16|1|uesc|1|invalid command name "URI::escape"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a65736361706522
LOG tmm1[3744] BNCi16|1|uri|0|/a%0d%0aX:%20y?q=<b>"&'%0d%0a|2f61253064253061583a253230793f713d3c623e222627253064253061
LOG tmm1[3744] BNCi16|1|path|0|/a%0d%0aX:%20y|2f61253064253061583a25323079
LOG tmm1[3744] BNCi16|1|pathn|0|/a%0D%0AX%3A%20y|2f612530442530415825334125323079
LOG tmm1[3744] BNCi16|1|cip|0|192.168.9.80|3139322e3136382e392e3830
LOG tmm1[3744] BNCi16|1|cport|0|37366|3337333636
LOG tmm1[3744] BNCi16|1|html|1|invalid command name "HTML::encode"|696e76616c696420636f6d6d616e64206e616d65202248544d4c3a3a656e636f646522
LOG tmm1[3744] BNCi16|1|uenc|0||
LOG tmm1[3744] BNCi16|1|uencc|1|invalid command name "URI::encode_component"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a656e636f64655f636f6d706f6e656e7422
LOG tmm1[3744] BNCi16|1|uesc|1|invalid command name "URI::escape"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a65736361706522
LOG tmm1[3744] BNCi16|1|uri|0|http://h/x|687474703a2f2f682f78
LOG tmm1[3744] BNCi16|1|path|0|/x|2f78
LOG tmm1[3744] BNCi16|1|pathn|0|/x|2f78
LOG tmm1[3744] BNCi16|1|cip|0|192.168.9.80|3139322e3136382e392e3830
LOG tmm1[3744] BNCi16|1|cport|0|37372|3337333732
LOG tmm3[3744] BNCi16|1|html|1|invalid command name "HTML::encode"|696e76616c696420636f6d6d616e64206e616d65202248544d4c3a3a656e636f646522
LOG tmm3[3744] BNCi16|1|uenc|0||
LOG tmm3[3744] BNCi16|1|uencc|1|invalid command name "URI::encode_component"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a656e636f64655f636f6d706f6e656e7422
LOG tmm3[3744] BNCi16|1|uesc|1|invalid command name "URI::escape"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a65736361706522
LOG tmm3[3744] BNCi16|1|uri|0|*|2a
LOG tmm3[3744] BNCi16|1|path|0|*|2a
LOG tmm3[3744] BNCi16|1|pathn|0|*|2a
LOG tmm3[3744] BNCi16|1|cip|0|192.168.9.80|3139322e3136382e392e3830
LOG tmm3[3744] BNCi16|1|cport|0|37380|3337333830
LOG tmm2[3744] BNCi16|1|html|1|invalid command name "HTML::encode"|696e76616c696420636f6d6d616e64206e616d65202248544d4c3a3a656e636f646522
LOG tmm2[3744] BNCi16|1|uenc|0||
LOG tmm2[3744] BNCi16|1|uencc|1|invalid command name "URI::encode_component"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a656e636f64655f636f6d706f6e656e7422
LOG tmm2[3744] BNCi16|1|uesc|1|invalid command name "URI::escape"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a65736361706522
LOG tmm2[3744] BNCi16|1|uri|0|//evil.example/x|2f2f6576696c2e6578616d706c652f78
LOG tmm2[3744] BNCi16|1|path|0|//evil.example/x|2f2f6576696c2e6578616d706c652f78
LOG tmm2[3744] BNCi16|1|pathn|0|/evil.example/x|2f6576696c2e6578616d706c652f78
LOG tmm2[3744] BNCi16|1|cip|0|192.168.9.80|3139322e3136382e392e3830
LOG tmm2[3744] BNCi16|1|cport|0|37392|3337333932
LOG tmm2[3744] BNCi16|1|html|1|invalid command name "HTML::encode"|696e76616c696420636f6d6d616e64206e616d65202248544d4c3a3a656e636f646522
LOG tmm2[3744] BNCi16|1|uenc|0||
LOG tmm2[3744] BNCi16|1|uencc|1|invalid command name "URI::encode_component"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a656e636f64655f636f6d706f6e656e7422
LOG tmm2[3744] BNCi16|1|uesc|1|invalid command name "URI::escape"|696e76616c696420636f6d6d616e64206e616d6520225552493a3a65736361706522
LOG tmm2[3744] BNCi16|1|uri|0|/\evil.example/x|2f5c6576696c2e6578616d706c652f78
LOG tmm2[3744] BNCi16|1|path|0|/\evil.example/x|2f5c6576696c2e6578616d706c652f78
LOG tmm2[3744] BNCi16|1|pathn|0|/evil.example/x|2f6576696c2e6578616d706c652f78
LOG tmm2[3744] BNCi16|1|cip|0|192.168.9.80|3139322e3136382e392e3830
LOG tmm2[3744] BNCi16|1|cport|0|37408|3337343038
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
