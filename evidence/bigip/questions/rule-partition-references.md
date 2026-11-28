# TS-08: is a pool in another partition reachable from a rule by a relative name?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 26
- **Waiting on it:** `bigip-report-gen-rust` `certs::orphan_reachability_is_partition_aware`, `constrained_pattern_filters_orphans_by_name`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader, mcpd references | A `/TenantA` rule with `pool web_b` (only in `/TenantB`) or a pool that exists nowhere loads; relative names in a non-`/Common` rule are not tracked against either partition; an absolute `/TenantB/web_b` is tracked; a relative name in a `/Common` rule is tracked. | [rule-partition-references-21.1](../rule-partition-references-21.1.md) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 26:

```markdown
26. **TS-08, partition-aware reachability.** Tests: `bigip-report-gen-rust` `certs::orphan_reachability_is_partition_aware`, `constrained_pattern_filters_orphans_by_name`. In `/TenantA` a rule referencing `pool web_b` where `web_b` exists only in `/TenantB`; save and load it. Confirms: the load fails (or the reference is unresolved), so a pool in another partition is not reachable from a rule in `/TenantA` without its full path, and a pool referenced only from a rule of its own partition is not an orphan.
```


## What the answers mean

Loader support for cross-partition reachability is absent; the report's partition-aware orphan logic should not count a relative reference from another partition as keeping a pool alive. Run-time selection is not measured.

## Still open

Other releases.
