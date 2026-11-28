# Which profile kinds admit the HTTP events without an `http` profile?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q18
- **Waiting on it:** `tcl_bigip::hud_chain` and BIGIP6038 (type `http2`, `http-compression`, `web-acceleration`, `http-proxy-connect` as HTTP)
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

`tcl-bigip` maps these profile kinds to HTTP.

## What is needed

A rule with `HTTP_REQUEST` attached to a virtual server whose only HTTP-family profile is each kind.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | attach | `http2`: refused, `Required profile profile_http not present`. `httpcompression` and `webacceleration`: refused, they require an HTTP profile. `http-proxy-connect`: refused, `HTTP_REQUEST event … requires an associated HTTP or FASTHTTP profile`. `fasthttp` alone: accepted and `HTTP_REQUEST` fires. | [profile-kind-http2-alone](../../tcl/bigip-bq-profile-kind-http2-alone.md) · [profile-kind-http-compression-alone](../../tcl/bigip-bq-profile-kind-http-compression-alone.md) · [profile-kind-web-acceleration-alone](../../tcl/bigip-bq-profile-kind-web-acceleration-alone.md) · [profile-kind-http-proxy-connect-alone](../../tcl/bigip-bq-profile-kind-http-proxy-connect-alone.md) · [profile-kind-fasthttp-alone](../../tcl/bigip-bq-profile-kind-fasthttp-alone.md) |

All evidence files for this question:

- [profile-kind-fasthttp-alone](../../tcl/bigip-bq-profile-kind-fasthttp-alone.md)
- [profile-kind-http-compression-alone](../../tcl/bigip-bq-profile-kind-http-compression-alone.md)
- [profile-kind-http-proxy-connect-alone](../../tcl/bigip-bq-profile-kind-http-proxy-connect-alone.md)
- [profile-kind-http2-alone](../../tcl/bigip-bq-profile-kind-http2-alone.md)
- [profile-kind-web-acceleration-alone](../../tcl/bigip-bq-profile-kind-web-acceleration-alone.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q18:

```markdown
- **Q18. Profile kinds that admit the HTTP events.** Test `http2`, `http-compression`, `web-acceleration` and `http-proxy-connect` alone; `tcl-bigip` maps them all to HTTP. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)). `tcl_bigip::hud_chain` and BIGIP6038 type them as HTTP until answered.
```


## What the answers mean

Only `http` and `fasthttp` satisfy the HTTP event requirement; the other four need `http` beside them. The mapping in `tcl-bigip` should not treat them as HTTP on their own.

## Still open

Other releases.
