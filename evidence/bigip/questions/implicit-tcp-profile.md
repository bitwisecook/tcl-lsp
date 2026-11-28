# Does a TCP virtual server declared with `profiles { http }` and no transport profile get `tcp`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q19
- **Waiting on it:** `validator.rs:715`; `tcl_bigip::hud_chain` `impliedFilters`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The validator assumes `tcp` is added.

## What is needed

Create the virtual server, list its profiles, send traffic.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | attach + traffic | The stored virtual server lists `http` and `tcp` (both `context all`); traffic works and `PROFILE::exists tcp` is 1. | [implicit-tcp-http-only](../../tcl/bigip-bq-implicit-tcp-http-only.md) |

All evidence files for this question:

- [implicit-tcp-http-only](../../tcl/bigip-bq-implicit-tcp-http-only.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q19:

```markdown
- **Q19. Implicit `tcp`.** Does a TCP virtual with `profiles { http }` and no transport profile get `tcp`? `validator.rs:715` assumes it does. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)). `tcl_bigip::hud_chain` reports the assumption as `impliedFilters`.
```


## What the answers mean

The assumption holds on 21.1.

## Still open

Other releases.
