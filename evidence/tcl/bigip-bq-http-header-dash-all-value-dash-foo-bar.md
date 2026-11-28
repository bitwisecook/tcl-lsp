# `HTTP::header` with a `-all` or `-foo` first word: value-dash-foo-bar

## Question

Follow-up to the `HTTP::header value -all :S` side effect (a header named `-all` appeared): is `-all` an option, or is this the two-argument setter form? Is the header sent to the server, and does a plain read of an absent header insert one? The registry must model which form is chosen and the LSP must not report a load-valid line as an error.

Filed under [http-header-pseudo-names](../bigip/questions/http-header-pseudo-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The pool member is a raw capture server that records the request bytes and never answers, so curl times out; the evidence is the rule's log line and, where recorded, the bytes the server received.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { set before [HTTP::header names]; set r [HTTP::header value -foo bar]; log local0. "BNCda|value-dash-foo-bar|ret=$r|before=$before|after=[HTTP::header names]|dashall=[HTTP::header value -all]|count=[HTTP::header count -all]" }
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
TRAFFIC rc=0 $ curl -s -m3 -o /dev/null -H 'Host: da.example' http://192.168.9.24:19912/da || true
TRAFFIC rc=0 $ pool member: raw capture server on 192.168.9.80:19920 (proto_peers.py raw-server); bytes received
GET /da HTTP/1.1⟦CRLF⟧
Host: da.example⟦CRLF⟧
User-Agent: curl/8.18.0⟦CRLF⟧
Accept: */*⟦CRLF⟧
-foo: bar⟦CRLF⟧
⟦CRLF⟧
LOG tmm3[28937] BNCda|value-dash-foo-bar|ret=|before=Host User-Agent Accept|after=Host User-Agent Accept -foo|dashall=|count=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
