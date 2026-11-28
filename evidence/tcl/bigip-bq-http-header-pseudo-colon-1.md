# `HTTP::header` pseudo-header search over HTTP/1 (colon-1)

## Question

Owner's recollection (2026-11-28): `HTTP::header :S`, undocumented, relates to the HTTP/1 start line. Which pseudo-header names does `HTTP::header` accept over HTTP/1 (request and response), what does each do, and can they be read back? The LSP needs this to stop flagging these names as typos and to model the start-line rewrite.

Filed under [http-header-pseudo-names](../bigip/questions/http-header-pseudo-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

A sweep of candidate names through the read subcommands and, in colon-3, `replace` with a placeholder value (which broke the message; curl saw no response).

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
  set out {}
  foreach c [split {ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789} {}] {
    foreach k [list ":$c" "$c:"] {
      if {[catch {HTTP::header value $k} v]} { lappend out "$k=ERR:$v" } elseif {$v ne ""} { lappend out "$k=$v" }
    }
  }
  foreach k {: :: :method :path :scheme :authority :status} { if {[catch {HTTP::header value $k} v]} { lappend out "$k=ERR:$v" } elseif {$v ne ""} { lappend out "$k=$v" } }
  log local0. "BNChs|req|names=[HTTP::header names]|count=[HTTP::header count]|[join $out |]"
}
when HTTP_RESPONSE {
  set out {}
  foreach c [split {ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789} {}] {
    foreach k [list ":$c" "$c:"] {
      if {[catch {HTTP::header value $k} v]} { lappend out "$k=ERR:$v" } elseif {$v ne ""} { lappend out "$k=$v" }
    }
  }
  foreach k {: :: :method :path :scheme :authority :status} { if {[catch {HTTP::header value $k} v]} { lappend out "$k=ERR:$v" } elseif {$v ne ""} { lappend out "$k=$v" } }
  log local0. "BNChs|resp|names=[HTTP::header names]|count=[HTTP::header count]|[join $out |]"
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
TRAFFIC rc=0 $ curl -sS -m5 -o /dev/null -w '%{http_code}\n' -H 'Host: hs.example' http://192.168.9.24:19912/path?q=1
200
LOG tmm1[7670] BNChs|req|names=Host User-Agent Accept|count=3|
LOG tmm1[7670] BNChs|resp|names=Server Date Content-Length|count=3|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
