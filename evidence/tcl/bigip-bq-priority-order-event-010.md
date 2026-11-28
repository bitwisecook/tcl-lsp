# Effective order of `when HTTP_REQUEST priority 010`

## Question

bigip-name-checks section 6 item 18 (f): the accepted literal priority spellings `010`, `+10` and `0xA`, and the file-level form. Which effective priority results? A marker handler at the spelling under test runs with control handlers at priorities 7, 9 and 11 in another rule; the order distinguishes 8 (octal) from 10.

Filed under [rule-loader-top-level-statements](../bigip/questions/rule-loader-top-level-statements.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST priority 010 { log local0. "BNC18o|marker-010" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST priority 7 { log local0. "BNC18o|c7" }
when HTTP_REQUEST priority 9 { log local0. "BNC18o|c9" }
when HTTP_REQUEST priority 11 { log local0. "BNC18o|c11" }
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
backend /x Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG tmm2[3744] BNC18o|c7
LOG tmm2[3744] BNC18o|marker-010
LOG tmm2[3744] BNC18o|c9
LOG tmm2[3744] BNC18o|c11
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
