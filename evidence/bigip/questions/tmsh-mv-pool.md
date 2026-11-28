# Does `tmsh mv ltm pool` exist, and which references does it update?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q24
- **Waiting on it:** 361; rename refactorings that rely on tmsh
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

A rename tool needs to know what the appliance rewrites.

## What is needed

`mv` on a pool referenced by a virtual server and by rules.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | tmsh | Disabled by default (`sys db mcpd.mvenabled false`). Enabled: refused while any rule names the pool (absolute or relative); with only a virtual-server reference it moves and rewrites the virtual server's `pool`. With a published LTM policy action `forward select pool` and a data-group value naming it, it moves; the policy action is rewritten, the data-group value is not (run 4). | [tmsh-mv-21.1](../tmsh-mv-21.1.md) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q24:

```markdown
- **Q24. `tmsh mv ltm pool`.** Does it exist on 17.1 and 21.1, and which references does it update: VS, policy, iRule literals? **Open**, for a lab probe ([361](../../design/registry/model/361-spectcl-f5-iapps-tmsh.md)).
```


## What the answers mean

`mv` never rewrites iRule text; it refuses instead. It rewrites typed references (virtual-server default pool, LTM policy actions) and leaves data-group values, which are plain strings.

## Still open

Nothing for 21.x.
