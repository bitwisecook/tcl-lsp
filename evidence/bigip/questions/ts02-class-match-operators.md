# TS-02: `class match` operators and `--`

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 20
- **Waiting on it:** `live_session_class_match_honours_every_operator`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `abc`: all 1; `ab`: all 0; `xabc`: ends_with/contains 1; `/x/y`: starts_with/contains 1. A value `-dash` is taken as an option without `--` (`bad option "-dash"`) and matches with `--`. | [ts02-class-match-operators](../../tcl/bigip-bq-ts02-class-match-operators.md) |

All evidence files for this question:

- [ts02-class-match-operators](../../tcl/bigip-bq-ts02-class-match-operators.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 20:

```markdown
20. **TS-02, `class match` operators.** Test: `live_session_class_match_honours_every_operator`. Create a string data group `dg` with the records the test names (a hit and a miss), and log `[class match $v equals dg]`, `starts_with`, `ends_with`, `contains`, and `[class match -- $v equals dg]` for a `$v` that begins with `-`. Confirms: each call returns the 0 or 1 the test asserts, and `--` ends the option scan.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Other releases.
