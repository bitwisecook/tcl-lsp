# TS-10: `MQTT::payload` round trip of non-UTF-8 bytes

## Question

bigip-name-checks section 6 item 28 (TS-10), test `mqtt_payload_roundtrip_fires_s110`: does reading `MQTT::payload` and writing it back with `MQTT::payload replace` change the bytes the broker receives? Does a bare read in the ingress event need `MQTT::collect` (the test expects IRULE1006 for it)?

Filed under [ts10-payload-roundtrip](../bigip/questions/ts10-payload-roundtrip.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} mqtt {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The client and the broker are `scripts/dev/bigip-probes/bq/proto_peers.py` on the traffic host: the client sends CONNECT, a QoS 0 PUBLISH on topic `t` with payload bytes `61 ff fe c3 a9 7a`, and DISCONNECT; the broker answers CONNACK and logs each PUBLISH payload in hexadecimal (the `PUBLISH topic=t payload=` line).

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when MQTT_CLIENT_INGRESS {
  log local0. "BNCmq|type|[MQTT::type]"
  if {[MQTT::type] eq "PUBLISH"} {
    set c [catch {MQTT::payload} p]
    if {$c == 0} { binary scan $p H* h; log local0. "BNCmq|read|$c|[string length $p]|$h"
      set c2 [catch {MQTT::payload replace $p} r2]; binary scan [MQTT::payload] H* h2; log local0. "BNCmq|replaced|$c2|$r2|$h2"
    } else { log local0. "BNCmq|read|$c|$p" }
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
TRAFFIC rc=0 $ printf '' > /var/tmp/bnc_mqtt.log; python3 /var/tmp/bnc_proto_peers.py mqtt-publish 192.168.9.24 19912 61fffec3a97a; sleep 1; cat /var/tmp/bnc_mqtt.log
CONNACK 20020000
SENT 61fffec3a97a
PUBLISH topic=t payload=
LOG tmm3[3928] BNCmq|type|CONNECT
LOG tmm3[3928] BNCmq|type|PUBLISH
LOG tmm3[3928] BNCmq|read|0|0|
LOG tmm3[3928] BNCmq|replaced|0||
LOG tmm3[3928] BNCmq|type|DISCONNECT
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
