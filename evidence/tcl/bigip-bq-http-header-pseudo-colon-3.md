# `HTTP::header` pseudo-header search over HTTP/1 (colon-3)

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
  set o {}
  foreach f [list {HTTP::header at 0} {HTTP::header at 1} {HTTP::header at -1} {HTTP::header values :S} {HTTP::header count :S} {HTTP::header value :S 0} {HTTP::header value -all :S} {HTTP::header names -all} {HTTP::header lws} {HTTP::header is_redirect} {HTTP::header value {:S}} {HTTP::header value " :S"} {HTTP::header value :status} {HTTP::header value ":Status"}] {
    if {[catch $f r]} { set r "ERR:$r" }
    lappend o "$f=$r"
  }
  foreach k {:S :M :U :V :R :P :H} {
    set c [catch {HTTP::header replace $k BNQ} r1]
    lappend o "replace$k=$c:$r1:after=[HTTP::header value $k]:names=[HTTP::header names]"
    catch {HTTP::header remove $k}
  }
  log local0. "BNChs3|req|[HTTP::version]|[join $o |]"
}
when HTTP_RESPONSE {
  set o {}
  foreach f [list {HTTP::header at 0} {HTTP::header at 1} {HTTP::header at -1} {HTTP::header values :S} {HTTP::header count :S} {HTTP::header value :S 0} {HTTP::header value -all :S} {HTTP::header names -all} {HTTP::header lws} {HTTP::header is_redirect} {HTTP::header value {:S}} {HTTP::header value " :S"} {HTTP::header value :status} {HTTP::header value ":Status"}] {
    if {[catch $f r]} { set r "ERR:$r" }
    lappend o "$f=$r"
  }
  foreach k {:S :M :U :V :R :P :H} {
    set c [catch {HTTP::header replace $k BNQ} r1]
    lappend o "replace$k=$c:$r1:after=[HTTP::header value $k]:names=[HTTP::header names]"
    catch {HTTP::header remove $k}
  }
  log local0. "BNChs3|resp|[HTTP::status]|[join $o |]"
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
TRAFFIC rc=1 $ curl -sS -m5 -o /dev/null -w '%{http_code}\n' -H 'Host: hs.example' http://192.168.9.24:19912/a?b=1
000
curl: (1) Unsupported HTTP/1 subversion in response
TRAFFIC rc=1 $ curl -sS -m5 --http1.0 -o /dev/null -w '%{http_code}\n' http://192.168.9.24:19912/v10
000
curl: (1) Unsupported HTTP/1 subversion in response
LOG tmm1[28937] BNChs3|req|1.1|HTTP::header at 0=Host|HTTP::header at 1=User-Agent|HTTP::header at -1=|HTTP::header values :S=|HTTP::header count :S=0|HTTP::header value :S 0=ERR:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header value :S 0"|HTTP::header value -all :S=|HTTP::header names -all=ERR:Invalid number of arguments (line 1)     invoked from within "HTTP::header names -all"|HTTP::header lws=0|HTTP::header is_redirect=0|HTTP::header value {:S}=|HTTP::header value " :S"=|HTTP::header value :status=|HTTP::header value ":Status"=|replace:S=1:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Host User-Agent Accept -all|replace:M=0::after=:names=Host User-Agent Accept -all|replace:U=0::after=:names=Host User-Agent Accept -all|replace:V=1:ERR_ARG (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Host User-Agent Accept -all|replace:R=1:ERR_NOT_SUPPORTE
LOG tmm1[28937] BNChs3|resp|0|HTTP::header at 0=Server|HTTP::header at 1=Date|HTTP::header at -1=|HTTP::header values :S=|HTTP::header count :S=0|HTTP::header value :S 0=|HTTP::header value -all :S=|HTTP::header names -all=ERR:Invalid number of arguments (line 1)     invoked from within "HTTP::header names -all"|HTTP::header lws=0|HTTP::header is_redirect=0|HTTP::header value {:S}=|HTTP::header value " :S"=|HTTP::header value :status=|HTTP::header value ":Status"=|replace:S=0::after=:names=Server Date Connection Content-Type Content-Length -all|replace:M=1:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Server Date Connection Content-Type Content-Length -all|replace:U=1:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Server Date Connection Content-Type Content-Length -all|replace:V=1:ERR_ARG (line 1)     invoked from within "HTTP::header repla
LOG tmm2[28937] BNChs3|req|1.0|HTTP::header at 0=Host|HTTP::header at 1=User-Agent|HTTP::header at -1=|HTTP::header values :S=|HTTP::header count :S=0|HTTP::header value :S 0=ERR:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header value :S 0"|HTTP::header value -all :S=|HTTP::header names -all=ERR:Invalid number of arguments (line 1)     invoked from within "HTTP::header names -all"|HTTP::header lws=0|HTTP::header is_redirect=0|HTTP::header value {:S}=|HTTP::header value " :S"=|HTTP::header value :status=|HTTP::header value ":Status"=|replace:S=1:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Host User-Agent Accept -all|replace:M=0::after=:names=Host User-Agent Accept -all|replace:U=0::after=:names=Host User-Agent Accept -all|replace:V=1:ERR_ARG (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Host User-Agent Accept -all|replace:R=1:ERR_NOT_SUPPORTE
LOG tmm2[28937] BNChs3|resp|0|HTTP::header at 0=Server|HTTP::header at 1=Date|HTTP::header at -1=|HTTP::header values :S=|HTTP::header count :S=0|HTTP::header value :S 0=|HTTP::header value -all :S=|HTTP::header names -all=ERR:Invalid number of arguments (line 1)     invoked from within "HTTP::header names -all"|HTTP::header lws=0|HTTP::header is_redirect=0|HTTP::header value {:S}=|HTTP::header value " :S"=|HTTP::header value :status=|HTTP::header value ":Status"=|replace:S=0::after=:names=Server Date Connection Content-Type Content-Length -all|replace:M=1:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Server Date Connection Content-Type Content-Length -all|replace:U=1:ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header replace $k BNQ":after=:names=Server Date Connection Content-Type Content-Length -all|replace:V=1:ERR_ARG (line 1)     invoked from within "HTTP::header repla
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
