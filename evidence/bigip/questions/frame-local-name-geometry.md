# How do empty, `$`-named and qualified local names behave in an F5 procedure frame?

- **Status:** answered on 21.1
- **Asked by:** `experiments/name-handling/f5/questions/`frame-local-name-geometry.md
- **Waiting on it:** the compiler's frame-local name model
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

C Tcl and Jim answers do not establish F5 behaviour.

## What is needed

The fixed finite source in each F5 context, recorded separately.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | Empty formal refused (`procedure "observed" has argument with no name`); an unbound `${}` read errors even with an empty global set (`can't read ""`), and a local `{}` shadows the global without changing it (`global_empty_after GLOBAL`); a `{$name}` formal is read by `${$name}` only; `inner::value` is namespace-owned (`parent namespace doesn't exist` on write). Identical in all four F5 contexts and tclsh 8.4.13 (8.5's message is `argument with no name`). In the tmsh contexts the unchanged source was refused at load (`undefined procedure: observed`), so a hex-carried copy ran. | [f5q-frame-local-name-geometry-tmm](../../tcl/bigip-bq-f5q-frame-local-name-geometry-tmm.md) · [frame-local-name-geometry-compiled](../../tcl/bigip-bq-frame-local-name-geometry-compiled.md) · [f5q-frame-local-name-geometry-cli](../../tcl/bigip-bq-f5q-frame-local-name-geometry-cli.md) · [f5q-frame-local-name-geometry-cli-hex](../../tcl/bigip-bq-f5q-frame-local-name-geometry-cli-hex.md) · [f5q-frame-local-name-geometry-iapp-hex](../../tcl/bigip-bq-f5q-frame-local-name-geometry-iapp-hex.md) |

All evidence files for this question:

- [f5q-frame-local-name-geometry-cli](../../tcl/bigip-bq-f5q-frame-local-name-geometry-cli.md)
- [f5q-frame-local-name-geometry-cli-hex](../../tcl/bigip-bq-f5q-frame-local-name-geometry-cli-hex.md)
- [f5q-frame-local-name-geometry-iapp](../../tcl/bigip-bq-f5q-frame-local-name-geometry-iapp.md)
- [f5q-frame-local-name-geometry-iapp-hex](../../tcl/bigip-bq-f5q-frame-local-name-geometry-iapp-hex.md)
- [f5q-frame-local-name-geometry-icall](../../tcl/bigip-bq-f5q-frame-local-name-geometry-icall.md)
- [f5q-frame-local-name-geometry-icall-hex](../../tcl/bigip-bq-f5q-frame-local-name-geometry-icall-hex.md)
- [f5q-frame-local-name-geometry-tclsh8.4](../../tcl/bigip-bq-f5q-frame-local-name-geometry-tclsh8.4.md)
- [f5q-frame-local-name-geometry-tclsh8.5](../../tcl/bigip-bq-f5q-frame-local-name-geometry-tclsh8.5.md)
- [f5q-frame-local-name-geometry-tmm](../../tcl/bigip-bq-f5q-frame-local-name-geometry-tmm.md)
- [frame-local-name-geometry-compiled](../../tcl/bigip-bq-frame-local-name-geometry-compiled.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/questions/frame-local-name-geometry.md`:

```markdown
# F5 procedure-local name geometry

Status: unanswered. No BIG-IP/TMM behavior is inferred from C Tcl or Jim.

Run the fixed cases in
`experiments/name-handling/results/frame-local-name-geometry/probe.tcl` only
in an isolated test iRule/harness, with unique harness procedure names. Record
the exact adapted source and any setup refusal. A tmsh shell or Linux tclsh
answer is a separate context and cannot answer TMM procedure behavior.

Record BIG-IP release/build, interpreter context, event and rule/namespace
scope, deployment/harness channel, exact source/argv, exit/completion codes and
full output/error text. Answer these questions separately:

- Does an empty procedure-local name shadow an empty global without changing it?
- Does an unbound procedure read of `${}` ignore an existing empty global?
- Are an empty formal, `$name` formal and `name` formal accepted, and which exact
  local does each body reference read?
- Is a relative `inner::value` name activation-local or namespace-owned?
- Do interpreter and compiled iRule channels return the same observed results?

Write answers and untouched transcripts under
`experiments/name-handling/f5/answers/frame-local-name-geometry/` on this branch.
Do not substitute results from another context or treat an unavailable case as
success.
```


## What the answers mean

F5 matches 8.4 for every case. The compiled channel differs in one way: a rule proc whose formal list has an empty name loads with no error and is silently not installed (`proc observed not found` at `call`), where the interpreted channel refuses the definition.

## Still open

Nothing for 21.x.
