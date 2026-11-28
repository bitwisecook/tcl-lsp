# Item 16: `IP::client_addr` and `TCP::client_port` for an IPv6 client

## Question

bigip-name-checks section 6 item 16: the registry colours `IP::client_addr`/`IP::remote_addr` as `IP_ADDRESS` (an address literal only) and `TCP::client_port` as `PORT`. What does TMM return for an IPv6 client?

Filed under [taint-getter-colours](../bigip/questions/taint-getter-colours.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The traffic host was given the temporary address `fd5b:6e63::80/64` (`ip -6 addr add`), and the appliance a self IP `bnc_self6` `fd5b:6e63::24/64` on VLAN `internal` (allow-service none, traffic-group-local-only). The rule and a virtual server `/Common/bnc_vs6` on `fd5b:6e63::24.19912` (`tcp`, `http`, no pool) were merged together, one request was sent with `curl 'http://[fd5b:6e63::24]:19912/v6'`, and everything was deleted and both addresses removed (`STEP` lines, in order: address added, self IP created, merge, request, address removed). Route-domain clients were not tested: the single-NIC VE has one VLAN, and a route domain needs its own.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { set a [IP::client_addr]; set p [TCP::client_port]; binary scan $a H* h; log local0. "BNCv6|$a|$h|$p|[IP::remote_addr]"; HTTP::respond 200 content "$a" }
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
LOG tmm[4293] BNCv6|fd5b:6e63::80|666435623a366536333a3a3830|42066|fd5b:6e63::80
STEP rc=0
STEP rc=0
STEP LOAD rc=0 Virtual address (/Common/fd5b:6e63::24) shares address with non-floating self IP (/Common/bnc_self6), so traffic-group is being kept at (/Common/traffic-group-local-only).
STEP fd5b:6e63::80 HTTP=200
rc=0
STEP rc=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
