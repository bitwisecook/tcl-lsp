# Which frame does `upvar 1` reach in a proc `call`ed from a handler, and from `RULE_INIT`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q34; `docs/work/name-handling/bigip-name-checks.md` section 6 item 40
- **Waiting on it:** iRules prompt; `tcl-irule-test` call frames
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | From `HTTP_REQUEST`: the proc wrote the handler's variable (`set-by-proc`), its local vanished, `info level` 3. From `RULE_INIT`: the write went to the global (`::bnq40v` exists, a `CLIENT_ACCEPTED` local does not). | [hud-proc-upvar-frame](../../tcl/bigip-bq-hud-proc-upvar-frame.md) |

All evidence files for this question:

- [hud-proc-upvar-frame](../../tcl/bigip-bq-hud-proc-upvar-frame.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q34:

```markdown
- **Q34. A called proc's frame.** Does `upvar 1` in a proc `call`ed from a handler reach the connection's variables, and from `RULE_INIT` the global frame? **Open**, for a lab probe; procedure: bigip-name-checks item 40.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 40:

```markdown
40. **Which frame a called proc's `upvar 1` reaches.** One rule: `proc bnq40p {} { upvar 1 bnq40v v; set v set-by-proc; set bnq40local 1; return [info level] }`, `when RULE_INIT { call bnq40p }`, `when CLIENT_ACCEPTED { log local0. "BNC40|ca|[info exists bnq40v]|[info exists ::bnq40v]" }`, `when HTTP_REQUEST { set lvl [call bnq40p]; log local0. "BNC40|req|$bnq40v|[info exists bnq40local]|$lvl" }`. Record ACCEPT or the loader message, then one request. Confirms the prompt if `req` shows `set-by-proc|0|…` (the proc wrote the handler's variable and its local vanished); the `ca` line and `lvl` show where the `RULE_INIT` call wrote (`0|1` means the global frame) and the proc's level.
```


## What the answers mean

`upvar 1` reaches the calling handler's connection frame; `RULE_INIT` runs at the global level.

## Still open

Other releases.
