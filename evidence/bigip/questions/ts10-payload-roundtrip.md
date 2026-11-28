# TS-10: is an `HTTP::payload` round trip of non-UTF-8 bytes lossy?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 28
- **Waiting on it:** server `irules::{payload_string_roundtrip_fires_s110, mqtt_payload_roundtrip_fires_s110, diameter_payload_roundtrip_fires_s110_without_collect_warning}`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `HTTP::payload`: no; `61 ff fe c3 a9 7a` read and replaced arrives unchanged at the server. | [ts10-payload-roundtrip-non-utf8](../../tcl/bigip-bq-ts10-payload-roundtrip-non-utf8.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `MQTT::payload`: yes. A bare read in `MQTT_CLIENT_INGRESS` without `MQTT::collect` returns empty, and replacing with it erases the payload (the broker receives an empty PUBLISH). After `MQTT::collect`, the read in `MQTT_CLIENT_DATA` gives 5 characters and the broker receives `61 ff fe e9 7a`: the UTF-8 pair `c3 a9` came back as one byte. | [ts10-mqtt-payload-roundtrip](../../tcl/bigip-bq-ts10-mqtt-payload-roundtrip.md) · [ts10-mqtt-payload-roundtrip-collect](../../tcl/bigip-bq-ts10-mqtt-payload-roundtrip-collect.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `DIAMETER::payload` in `DIAMETER_INGRESS` reads the AVP area with no collect (104 bytes of a Capabilities-Exchange-Request); after `replace` with itself the server received the same AVPs byte for byte, the User-Name bytes `61 ff fe c3 a9 7a` included. The `diameter` profile itself rewrote Host-IP-Address to the appliance's address. | [ts10-diameter-payload-roundtrip](../../tcl/bigip-bq-ts10-diameter-payload-roundtrip.md) |

All evidence files for this question:

- [ts10-diameter-payload-roundtrip](../../tcl/bigip-bq-ts10-diameter-payload-roundtrip.md)
- [ts10-mqtt-payload-roundtrip](../../tcl/bigip-bq-ts10-mqtt-payload-roundtrip.md)
- [ts10-mqtt-payload-roundtrip-collect](../../tcl/bigip-bq-ts10-mqtt-payload-roundtrip-collect.md)
- [ts10-payload-roundtrip-non-utf8](../../tcl/bigip-bq-ts10-payload-roundtrip-non-utf8.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 28:

```markdown
28. **TS-10, payload round trips.** Tests: server `irules::{payload_string_roundtrip_fires_s110, mqtt_payload_roundtrip_fires_s110, diameter_payload_roundtrip_fires_s110_without_collect_warning}`. Send a body of non-UTF-8 bytes (`\xff\xfe`) through `set p [HTTP::payload]; HTTP::payload replace 0 [string length $p] $p`, and the MQTT and Diameter equivalents. Confirms: the bytes seen by the server differ from what was sent (the round trip through a Tcl string is lossy), which is what S110 warns about; for Diameter, `DIAMETER::payload` needs no `collect` first.
```


## What the answers mean

S110's premise holds for `MQTT::payload` (UTF-8 decoded on read, written back as bytes) and not for `HTTP::payload`; the MQTT test's IRULE1006 expectation is right (an uncollected read is empty). `DIAMETER::payload` needs no collect and its read-and-replace round trip kept every byte, so the lossy-round-trip premise of S110 did not reproduce for Diameter.

## Still open

Nothing for 21.x.
