# TS-09: the unencoded and encoded forms the quick fixes claim

## Question

bigip-name-checks section 6 item 27 (TS-09): with `Host: "><b>x`, do the unencoded forms echo the raw value and the encoded ones not; does a CRLF in a header value split the header; is a `static::` write in `HTTP_REQUEST` visible per TMM only?

Filed under [ts09-quickfix-claims](../bigip/questions/ts09-quickfix-claims.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

`curl -i` shows the response headers. The `/static` URI is requested eight times on separate connections.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc bnq_html {s} { return [string map {& &amp; < &lt; > &gt; \" &quot; ' &#39;} $s] }
when RULE_INIT { set static::bnq_debug 0 }
when HTTP_REQUEST {
switch -- [HTTP::uri] {
/raw { HTTP::respond 200 content "<h1>[HTTP::host]</h1>" }
/enc { HTTP::respond 200 content "<h1>[call bnq_html [HTTP::host]]</h1>" }
/redir { HTTP::redirect "http://x/[HTTP::host]" }
/redir-enc { HTTP::redirect "http://x/[URI::encode [HTTP::host]]" }
/crlf { HTTP::respond 200 content crlf X-T "a\r\nX-Injected: b" }
/static { incr static::bnq_debug; HTTP::respond 200 content "tmm[TMM::cmp_unit] $static::bnq_debug" }
}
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
TRAFFIC rc=0 $ curl -sS -m5 -i -H 'Host: "><b>x' http://192.168.9.24:19912/raw
HTTP/1.0 200 OK
Server: BigIP
Connection: Keep-Alive
Content-Length: 15

<h1>"><b>x</h1>
TRAFFIC rc=0 $ curl -sS -m5 -i -H 'Host: "><b>x' http://192.168.9.24:19912/enc
HTTP/1.0 200 OK
Server: BigIP
Connection: Keep-Alive
Content-Length: 29

<h1>&quot;&gt;&lt;b&gt;x</h1>
TRAFFIC rc=0 $ curl -sS -m5 -i -H 'Host: "><b>x' http://192.168.9.24:19912/redir
HTTP/1.0 302 Moved Temporarily
Location: http://x/"><b>x
Server: BigIP
Connection: Keep-Alive
Content-Length: 0
TRAFFIC rc=0 $ curl -sS -m5 -i -H 'Host: "><b>x' http://192.168.9.24:19912/redir-enc
HTTP/1.0 302 Moved Temporarily
Location: http://x/%22%3E%3Cb%3Ex
Server: BigIP
Connection: Keep-Alive
Content-Length: 0
TRAFFIC rc=0 $ curl -sS -m5 -i -H 'Host: "><b>x' http://192.168.9.24:19912/crlf
HTTP/1.0 200 OK
X-T: a
X-Injected: b
Server: BigIP
Connection: Keep-Alive
Content-Length: 4

crlf
TRAFFIC rc=0 $ for i in 1 2 3 4 5 6 7 8; do curl -sS -m5 http://192.168.9.24:19912/static; echo; done
tmm2 1
tmm3 1
tmm0 1
tmm0 2
tmm3 2
tmm2 2
tmm1 1
tmm1 2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
