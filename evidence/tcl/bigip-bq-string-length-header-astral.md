# Character counts of a UTF-8 request header value in TMM

## Question

plan Q28 (TMM half) and bigip-name-checks section 6 item 11 (issue #2151): TMM has no `encoding` command and refuses a rule whose source holds a 4-byte UTF-8 literal, so the astral character arrives as a request header value. What do `string length`, `string bytelength` and `scan %c` report for `😀` (F0 9F 98 80), `é` and `中`?

Filed under [string-character-model](../bigip/questions/string-character-model.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
foreach h {X-A X-B X-C} {
set v [HTTP::header value $h]
scan [string index $v 0] %c f
binary scan $v H* hex
log local0. "BNC28h|$h|[string length $v]|[string bytelength $v]|$f|$hex"
}
HTTP::respond 200 content ok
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' -H 'X-A: 😀' -H 'X-B: é' -H 'X-C: 中' http://192.168.9.24:19912/x
ok HTTP=200
LOG tmm1[3744] BNC28h|X-A|4|4|240|f09f9880
LOG tmm1[3744] BNC28h|X-B|1|2|233|e9
LOG tmm1[3744] BNC28h|X-C|1|3|20013|2d
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
