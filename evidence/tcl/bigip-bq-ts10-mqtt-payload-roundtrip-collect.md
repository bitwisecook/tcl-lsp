# TS-10: `MQTT::payload` round trip after `MQTT::collect`

## Question

bigip-name-checks section 6 item 28 (TS-10): the collected variant. Without `MQTT::collect` the ingress read returned empty; after `MQTT::collect` in `MQTT_CLIENT_INGRESS`, does the read in `MQTT_CLIENT_DATA` and `replace` keep the bytes?

Filed under [ts10-payload-roundtrip](../bigip/questions/ts10-payload-roundtrip.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} mqtt {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Same client and broker as the uncollected case.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when MQTT_CLIENT_INGRESS { if {[MQTT::type] eq "PUBLISH"} { MQTT::collect; log local0. "BNCmq|collect" } }
when MQTT_CLIENT_DATA {
  set c [catch {MQTT::payload} p]; binary scan $p H* h; log local0. "BNCmq|data-read|$c|[string length $p]|$h"
  set c2 [catch {MQTT::payload replace $p} r2]; binary scan [MQTT::payload] H* h2; log local0. "BNCmq|data-replaced|$c2|$r2|$h2"
  MQTT::release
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
PUBLISH topic=t payload=61fffee97a
LOG tmm1[3928] BNCmq|collect
LOG tmm1[3928] BNCmq|data-read|0|5|61fffee97a
LOG tmm1[3928] BNCmq|data-replaced|0||61fffee97a
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
