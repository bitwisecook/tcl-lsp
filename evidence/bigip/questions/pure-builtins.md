# Are the 36 core builtins TMM shares with Tcl 8.4 pure under `f5-irules`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 33
- **Waiting on it:** `docs/generated/semantics-coverage.md` ("Pure under Tcl 8.4, not evidenced for F5")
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | The generated rule is refused at load: the loader checks literal arguments (`unmatched open brace in list`, `invalid index … end+1`, `wrong # args`) and refuses literal `namespace` and `file`. | [pure-builtins-literal-rule](../../tcl/bigip-bq-pure-builtins-literal-rule.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | With each call held in a variable: every `got` line matches the 8.4.13 `ref` line except `file extension`/`file rootname` (`invalid command name "file"`), `info sharedlibextension` (empty) and encoding-of-output differences for `\xe9`. | [pure-builtins-eval-rule](../../tcl/bigip-bq-pure-builtins-eval-rule.md) |

All evidence files for this question:

- [pure-builtins-eval-rule](../../tcl/bigip-bq-pure-builtins-eval-rule.md)
- [pure-builtins-literal-rule](../../tcl/bigip-bq-pure-builtins-literal-rule.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 33:

```markdown
33. **The core builtins TMM shares with Tcl 8.4** (issue #1712). Not a
    naming question; filed here because it needs a device. Purity is derived
    from source evidence, and the evidence for these 36 builtins is the
    tcl8.4.20 C source; TMM's Tcl is F5's fork of it, so under `f5-irules`
    they are not pure (`docs/generated/semantics-coverage.md`, "Pure under Tcl
    8.4, not evidenced for F5"): `concat`, `format`, `join`, `list`,
    `llength`, `lindex`, `linsert`, `lrange`, `lreplace`, `split`,
    `info complete`, `info sharedlibextension`, `namespace qualifiers`,
    `namespace tail`, `file extension`, `file rootname`, and `string`
    `bytelength`, `compare`, `equal`, `first`, `index`, `last`, `length`,
    `map`, `match`, `range`, `repeat`, `replace`, `tolower`, `totitle`,
    `toupper`, `trim`, `trimleft`, `trimright`, `wordend`, `wordstart`.
    Run `scripts/dev/bigip-probes/suites/12-pure-builtins.tcl` through
    `tclsh8.4` for the reference lines (`ref ID RESULT`), load the rule it
    prints after `---` on one virtual server and send one HTTP request. The
    rule logs one `got ID RESULT` line per probe, the result or the error
    message of 48 calls (empty, ASCII, `\xe9`, a list with braces,
    out-of-range indices, `end-1`, `-nocase`, a bad option), with ` CHANGED`
    appended when the call changed the event's `info vars` or `info procs`.
    tclsh 8.4.20 marks none changed. A builtin is evidenced pure for
    `f5-irules` when each of its `got` lines matches its `ref` line byte for
    byte; one whose line differs keeps no purity, and the difference is filed
    as its own check.
```


## What the answers mean

All except `file extension`, `file rootname` and `info sharedlibextension` are evidenced pure for `f5-irules`; the literal-argument checks mean some calls cannot be written literally at all.

## Still open

17.1.x, 17.5.x.
