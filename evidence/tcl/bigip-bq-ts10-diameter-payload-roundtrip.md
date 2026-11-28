# TS-10: `DIAMETER::payload` round trip of non-UTF-8 bytes

## Question

bigip-name-checks section 6 item 28 (TS-10), test `diameter_payload_roundtrip_fires_s110_without_collect_warning`: does reading `DIAMETER::payload` and writing it back with `DIAMETER::payload replace` change the bytes the server receives, and is the payload readable in the ingress event with no collect?

Filed under [ts10-payload-roundtrip](../bigip/questions/ts10-payload-roundtrip.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} diameter {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The client sends one Capabilities-Exchange-Request (version 1, command code 257, request flag) with Origin-Host, Origin-Realm, Host-IP-Address, Vendor-Id and Product-Name, plus User-Name (AVP 1) holding the bytes `61 ff fe c3 a9 7a`; the server records every byte it receives (`RECV` line). Uses the built-in `diameter` profile (not message routing). A first run with only the User-Name AVP was reset by the appliance before forwarding.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when DIAMETER_INGRESS {
  set c [catch {DIAMETER::payload} p]
  if {$c == 0} { binary scan $p H* h; log local0. "BNCdi|read|$c|[string length $p]|$h"
    set c2 [catch {DIAMETER::payload replace $p} r2]; binary scan [DIAMETER::payload] H* h2; log local0. "BNCdi|replaced|$c2|$r2|$h2"
  } else { log local0. "BNCdi|read|$c|$p" }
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
TRAFFIC rc=0 $ printf '' > /var/tmp/bnc_dia.log; python3 /var/tmp/bnc_proto_peers.py diameter-send 192.168.9.24 19912 61fffec3a97a; sleep 4; cat /var/tmp/bnc_dia.log
NOREPLY timed out
SENT 0100007c80000101000000000000000100000001000001084000001a636c69656e742e626e712e6578616d706c6500000000012840000013626e712e6578616d706c6500000001014000000e0001c0a8095000000000010a4000000c000000000000010d0000000b626e7100000000014000000e61fffec3a97a0000
RECV 0100007c80000101000000000000000100000001000001084000001a636c69656e742e626e712e6578616d706c6500000000012840000013626e712e6578616d706c6500000001014000000e0001c0a8091800000000010a4000000c000000000000010d0000000b626e7100000000014000000e61fffec3a97a0000
LOG tmm[3928] BNCdi|read|0|104|000001084000001a636c69656e742e626e712e6578616d706c6500000000012840000013626e712e6578616d706c6500000001014000000e0001c0a8095000000000010a4000000c000000000000010d0000000b626e7100000000014000000e61fffec3a97a0000
LOG tmm[3928] BNCdi|replaced|0||000001084000001a636c69656e742e626e712e6578616d706c6500000000012840000013626e712e6578616d706c6500000001014000000e0001c0a8095000000000010a4000000c000000000000010d0000000b626e7100000000014000000e61fffec3a97a0000
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
