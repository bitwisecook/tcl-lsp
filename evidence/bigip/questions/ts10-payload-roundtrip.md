# TS-10: is an `HTTP::payload` round trip of non-UTF-8 bytes lossy?

- **Status:** partly answered
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 28
- **Waiting on it:** server `irules::{payload_string_roundtrip_fires_s110, mqtt_payload_roundtrip_fires_s110, diameter_payload_roundtrip_fires_s110_without_collect_warning}`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | No: `61 ff fe c3 a9 7a` read and replaced arrives unchanged at the server. | [ts10-payload-roundtrip-non-utf8](../../tcl/bigip-bq-ts10-payload-roundtrip-non-utf8.md) |

All evidence files for this question:

- [ts10-payload-roundtrip-non-utf8](../../tcl/bigip-bq-ts10-payload-roundtrip-non-utf8.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 28:

```markdown
28. **TS-10, payload round trips.** Tests: server `irules::{payload_string_roundtrip_fires_s110, mqtt_payload_roundtrip_fires_s110, diameter_payload_roundtrip_fires_s110_without_collect_warning}`. Send a body of non-UTF-8 bytes (`\xff\xfe`) through `set p [HTTP::payload]; HTTP::payload replace 0 [string length $p] $p`, and the MQTT and Diameter equivalents. Confirms: the bytes seen by the server differ from what was sent (the round trip through a Tcl string is lossy), which is what S110 warns about; for Diameter, `DIAMETER::payload` needs no `collect` first.
```


## What the answers mean

The S110 warning's premise does not hold for `HTTP::payload` on 21.1.

## Still open

MQTT and Diameter; other releases.
