# Can `set`/`incr`/`foreach`/`dict with` read and write the empty name and a literal `{$name}`?

- **Status:** answered on 21.1
- **Asked by:** `experiments/name-handling/f5/questions/`ssa-empty-read-write-names.md
- **Waiting on it:** the SSA builder's empty and literal-dollar names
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | `empty_incr` 5; `empty_foreach` VALUE; `literal_dollar_foreach` VALUE; both `dict with` cases `invalid command name "dict"` (no `dict` in any F5 context). Matches tclsh 8.4.13; 8.5.13 also answers the `dict with` cases (VALUE). The unchanged source was refused at load in `cli script` and iCall; hex-carried copies ran. | [f5q-ssa-empty-read-write-names-tmm](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tmm.md) · [f5q-ssa-empty-read-write-names-iapp](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-iapp.md) · [f5q-ssa-empty-read-write-names-cli-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-cli-hex.md) |

All evidence files for this question:

- [f5q-ssa-empty-read-write-names-cli](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-cli.md)
- [f5q-ssa-empty-read-write-names-cli-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-cli-hex.md)
- [f5q-ssa-empty-read-write-names-iapp](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-iapp.md)
- [f5q-ssa-empty-read-write-names-iapp-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-iapp-hex.md)
- [f5q-ssa-empty-read-write-names-icall](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-icall.md)
- [f5q-ssa-empty-read-write-names-icall-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-icall-hex.md)
- [f5q-ssa-empty-read-write-names-tclsh8.4](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tclsh8.4.md)
- [f5q-ssa-empty-read-write-names-tclsh8.5](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tclsh8.5.md)
- [f5q-ssa-empty-read-write-names-tmm](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/questions/ssa-empty-read-write-names.md`:

```markdown
# F5 literal and empty variable read/write names

Status: unanswered. C/Jim observations are not F5/TMM observations. Return actual answers on the same `work` branch under experiments/name-handling/f5/answers/ssa-empty-read-write-names/. Do not replace an unavailable iRule operation with tmsh or a Linux tclsh result.

Run the unchanged finite source in an isolated supported TMM/iRule context through the actual platform harness. Its procedure helper uses uplevel only to keep each captured operation in the supplied scope. If that helper, command or declaration is unsupported, retain the complete setup/refusal output and the unreached cases. A separately adapted iRule must retain its full actual source and context; it is a different input.

Questions:

1. Can set/incr access the empty variable name, and does the captured result equal5?
2. Does foreach with a literal empty name bind the value read by ${}?
3. Does dict with preserve the literal dollar name {$name}, and separately the empty name?
4. Does foreach preserve the literal dollar name {$name}, distinct from name?
5. Does any answer differ between supported event/procedure contexts or interpreted versus compiled iRule entry? Measure only contexts actually available; do not infer an absent one.

Preserve appliance product/version/build, actual interpreter/context/channel/event, harness revision, full source bytes and SHA256, exact invocation, compile/setup status, per-case catch status/result, complete stdout/logs/stderr and cleanup outcome. Keep unsupported, unavailable and unreached stages distinct. Record allocation/trace/generation facts only when the harness actually exposes them. No Native compilation/frame/cell conclusion follows from a name result alone.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Other releases.
