# Where do iApp-created objects land, and how does `strict-updates` affect a later `tmsh modify`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q25
- **Waiting on it:** 361; iApp-owned object reporting
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

Reports and refactorings need the folder and the edit restriction.

## What is needed

Create objects from an implementation; modify them from outside with strict updates on and off.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | With the service created by `tmsh create sys application service`, the implementation runs in `/Common/<svc>.app` (`tmsh::pwd`) and a relative `tmsh::create` lands there; an absolute `/Common/…` name lands in `/Common`. Both carry `app-service /Common/<svc>.app/<svc>`. `strict-updates` defaults to enabled and refuses an outside modify (`010715bc:3: … must be updated using an application management interface`); disabled, the modify succeeds. | [iapp-folder-and-strict-updates](../../tcl/bigip-bq-iapp-folder-and-strict-updates.md) |

All evidence files for this question:

- [iapp-folder-and-strict-updates](../../tcl/bigip-bq-iapp-folder-and-strict-updates.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q25:

```markdown
- **Q25. iApp folders and `strict-updates`.** Which folder (`/Common/APP.app/`) do iApp-created objects land in, and how does `strict-updates` affect a later `tmsh::modify`? **Open**, for a lab probe ([361](../../design/registry/model/361-spectcl-f5-iapps-tmsh.md)).
```


## What the answers mean

A service created by a configuration merge instead lives in `/Common` with no `.app` folder (seen in the first attempt).

## Still open

Other releases.
