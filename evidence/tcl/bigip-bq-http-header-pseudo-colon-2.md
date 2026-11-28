# `HTTP::header` pseudo-header search over HTTP/1 (colon-2)

## Question

Owner's recollection (2026-11-28): `HTTP::header :S`, undocumented, relates to the HTTP/1 start line. Which pseudo-header names does `HTTP::header` accept over HTTP/1 (request and response), what does each do, and can they be read back? The LSP needs this to stop flagging these names as typos and to model the start-line rewrite.

Filed under [http-header-pseudo-names](../bigip/questions/http-header-pseudo-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

A sweep of candidate names through the read subcommands and, in colon-3, `replace` with a placeholder value (which broke the message; curl saw no response).

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { set o {}; lappend o ":S:v=[catch {HTTP::header value :S} r]:$r:bare=[catch {HTTP::header :S} r]:$r:ex=[catch {HTTP::header exists :S} r]:$r"; lappend o ":s:v=[catch {HTTP::header value :s} r]:$r:bare=[catch {HTTP::header :s} r]:$r:ex=[catch {HTTP::header exists :s} r]:$r"; lappend o ":M:v=[catch {HTTP::header value :M} r]:$r:bare=[catch {HTTP::header :M} r]:$r:ex=[catch {HTTP::header exists :M} r]:$r"; lappend o ":U:v=[catch {HTTP::header value :U} r]:$r:bare=[catch {HTTP::header :U} r]:$r:ex=[catch {HTTP::header exists :U} r]:$r"; lappend o ":V:v=[catch {HTTP::header value :V} r]:$r:bare=[catch {HTTP::header :V} r]:$r:ex=[catch {HTTP::header exists :V} r]:$r"; lappend o ":R:v=[catch {HTTP::header value :R} r]:$r:bare=[catch {HTTP::header :R} r]:$r:ex=[catch {HTTP::header exists :R} r]:$r"; lappend o ":H:v=[catch {HTTP::header value :H} r]:$r:bare=[catch {HTTP::header :H} r]:$r:ex=[catch {HTTP::header exists :H} r]:$r"; lappend o ":P:v=[catch {HTTP::header value :P} r]:$r:bare=[catch {HTTP::header :P} r]:$r:ex=[catch {HTTP::header exists :P} r]:$r"; lappend o ":Q:v=[catch {HTTP::header value :Q} r]:$r:bare=[catch {HTTP::header :Q} r]:$r:ex=[catch {HTTP::header exists :Q} r]:$r"; log local0. "BNChs2|req|[join $o |]|req=[HTTP::request]" }
when HTTP_RESPONSE { set o {}; lappend o ":S:v=[catch {HTTP::header value :S} r]:$r:bare=[catch {HTTP::header :S} r]:$r:ex=[catch {HTTP::header exists :S} r]:$r"; lappend o ":s:v=[catch {HTTP::header value :s} r]:$r:bare=[catch {HTTP::header :s} r]:$r:ex=[catch {HTTP::header exists :s} r]:$r"; lappend o ":M:v=[catch {HTTP::header value :M} r]:$r:bare=[catch {HTTP::header :M} r]:$r:ex=[catch {HTTP::header exists :M} r]:$r"; lappend o ":U:v=[catch {HTTP::header value :U} r]:$r:bare=[catch {HTTP::header :U} r]:$r:ex=[catch {HTTP::header exists :U} r]:$r"; lappend o ":V:v=[catch {HTTP::header value :V} r]:$r:bare=[catch {HTTP::header :V} r]:$r:ex=[catch {HTTP::header exists :V} r]:$r"; lappend o ":R:v=[catch {HTTP::header value :R} r]:$r:bare=[catch {HTTP::header :R} r]:$r:ex=[catch {HTTP::header exists :R} r]:$r"; lappend o ":H:v=[catch {HTTP::header value :H} r]:$r:bare=[catch {HTTP::header :H} r]:$r:ex=[catch {HTTP::header exists :H} r]:$r"; lappend o ":P:v=[catch {HTTP::header value :P} r]:$r:bare=[catch {HTTP::header :P} r]:$r:ex=[catch {HTTP::header exists :P} r]:$r"; lappend o ":Q:v=[catch {HTTP::header value :Q} r]:$r:bare=[catch {HTTP::header :Q} r]:$r:ex=[catch {HTTP::header exists :Q} r]:$r"; log local0. "BNChs2|resp|[join $o |]" }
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
TRAFFIC rc=0 $ curl -sS -m5 -o /dev/null -w '%{http_code}\n' -H 'Host: hs.example' http://192.168.9.24:19912/path?q=1
200
LOG tmm2[7670] BNChs2|req|:S:v=0::bare=0::ex=0:0|:s:v=0::bare=0::ex=0:0|:M:v=0::bare=0::ex=0:0|:U:v=0::bare=0::ex=0:0|:V:v=0::bare=0::ex=0:0|:R:v=0::bare=0::ex=0:0|:H:v=0::bare=0::ex=0:0|:P:v=0::bare=0::ex=0:0|:Q:v=0::bare=0::ex=0:0|req=GET /path?q=1 HTTP/1.1  Host: hs.example  User-Agent: curl/8.18.0  Accept: */*⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧
LOG tmm2[7670] BNChs2|resp|:S:v=0::bare=0::ex=0:0|:s:v=0::bare=0::ex=0:0|:M:v=0::bare=0::ex=0:0|:U:v=0::bare=0::ex=0:0|:V:v=0::bare=0::ex=0:0|:R:v=0::bare=0::ex=0:0|:H:v=0::bare=0::ex=0:0|:P:v=0::bare=0::ex=0:0|:Q:v=0::bare=0::ex=0:0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
