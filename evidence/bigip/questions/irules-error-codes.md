# Which `errorCode` does a failing iRules command set, can a rule read it after `catch`, and does `catch` stop the abort?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q26; `docs/work/name-handling/bigip-name-checks.md` section 6 item 39
- **Waiting on it:** `docs/design/registry/model/392-error-codes.md`; `tcl-irule-test` error edge
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The error-code model for iRules commands is unmeasured.

## What is needed

Caught failures of several iRules and Tcl commands; uncaught error with later handlers.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | iRules command failures (`IP::addr`, missing `class`, `HTTP::header` arity, second `HTTP::respond`) and an unknown command leave `::errorCode` unchanged (`NONE` as preset); `error msg {} {CODE}` and `expr {1/0}` (`ARITH DIVZERO {divide by zero}`) set it. `::errorInfo` is set for all. There is no local `errorCode` in the handler. `catch` stops the abort: the handler continues. | [errorcode-irules-commands](../../tcl/bigip-bq-errorcode-irules-commands.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Uncaught: the client is reset (`iRule execution error`), later handlers in other rules and `HTTP_RESPONSE` do not run, `CLIENT_CLOSED` does. | [hud-uncaught-error](../../tcl/bigip-bq-hud-uncaught-error.md) |

All evidence files for this question:

- [errorcode-irules-commands](../../tcl/bigip-bq-errorcode-irules-commands.md)
- [hud-uncaught-error](../../tcl/bigip-bq-hud-uncaught-error.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q26:

```markdown
- **Q26. Error codes in iRules.** Which `-errorcode` does a failing iRules command set, can a rule read `$::errorCode` after `catch`, and does `catch` stop an iRules command failure from aborting the rule? **Open**, for a lab probe ([392](../../design/registry/model/392-error-codes.md)). The uncaught-error half: bigip-name-checks item 39.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 39:

```markdown
39. **An uncaught error in a handler.** `bnc_ra`: `when HTTP_REQUEST priority 100 { log local0. "BNC39|a"; error bnq39 }`; `bnc_rb`: `when HTTP_REQUEST priority 300 { log local0. "BNC39|b" }`, `when HTTP_RESPONSE { log local0. "BNC39|resp" }`, `when CLIENT_CLOSED { log local0. "BNC39|closed" }`. Send one request with `curl -v`. Record the client outcome (response, RST or close), the error line in `/var/log/ltm`, and which of `b`, `resp`, `closed` appear. Confirms the prompt if the connection is aborted and neither `b` nor `resp` appears; `closed` decides whether CLIENT_CLOSED still fires, which `tcl-irule-test` needs for its error edge.
```


## What the answers mean

iRules commands raise plain errors without an error code.

## Still open

Other releases.
