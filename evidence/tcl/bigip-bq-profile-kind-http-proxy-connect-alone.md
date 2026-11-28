# An `HTTP_REQUEST` rule on a virtual server with `http-proxy-connect` and no `http` profile

## Question

plan Q18: which profile kinds admit the HTTP events? A rule with `HTTP_REQUEST` is attached to a virtual server whose only HTTP-family profile is `http-proxy-connect`. `tcl-bigip` maps them all to HTTP; `tcl_bigip::hud_chain` and BIGIP6038 type them as HTTP until answered.

Filed under [http-profile-kinds](../bigip/questions/http-profile-kinds.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http-proxy-connect {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The profile list is `tcp {} http-proxy-connect {}`; the names are the built-in parent profiles of each kind on 21.1.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { log local0. "BNC18p|[HTTP::uri]" }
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
VIRTUAL rc=1 01071912:3: HTTP_REQUEST event in rule (/Common/bnc_ra) requires an associated HTTP or FASTHTTP profile on the virtual-server (/Common/bnc_vs).
Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
