# In an APL callback, does `[list {]} yes]` parse; and how does the config reader bound a quoted name with `{` and a rule word with an interior quote?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 7
- **Waiting on it:** `BigIpExecutionContext::IAppPresentationTclCallback`; the native editor and tree-sitter configuration readers (they disagree on boundaries)
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

About 150 APL callback executions are on record (`evidence/tcl/bigip-apl-*.md`), but not these boundary cases.

## What is needed

Export, import and callback result for an optional expression containing `[list {]} yes]`, with a simple bracketed control; a disposable config with a quoted object name containing `{` followed by a sibling stanza; a rule stanza with `set x a"` against the braced form.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | APL import + browser render | APL half: a choice callback `return [list {]} yes]` imports and runs; its options are newline-split, so it renders as the single option `\] yes` (control `[list x yes]` renders as `x yes`); joined with newlines it renders `]` and `yes`, and selecting `yes` reveals an `optional ( probe.sel == "yes" )` field. Bracketed Tcl inside the `optional` expression is refused at import (`Invalid character ([)`). | [apl-callback-boundaries-21.1](../apl-callback-boundaries-21.1.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | tmsh configuration reader | Config-reader half: a quoted object name containing `{` is refused as an invalid object name and the whole merge fails (the sibling is not created); a rule word `set x a"` loads, runs to `a"` like the braced `{a"}`, and is saved back byte for byte. | [config-reader-boundaries-21.1](../config-reader-boundaries-21.1.md) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 7:

```markdown
7. **APL Tcl callbacks.** `BigIpExecutionContext::IAppPresentationTclCallback`
   is documented as never measured, yet `evidence/tcl/bigip-apl-*.md` records
   about 150 callback executions on 21.1.0.1. Is that context now in scope?
   Parser review follow-up, pending device evidence: capture the exported APL source,
   import outcome and selected field/callback result with an optional expression containing
   `[list {]} yes]`. The braced first element contains a literal closing bracket.
   Compare a simple bracketed expression in the same context. Record TMOS version and
   original source range. Prior callback measurements do not answer this boundary case.

   Separate config-reader probe: in a disposable config, observe load, save and block
   identity for a quoted object name containing an opening brace followed by a sibling
   stanza. Also compare an iRule stanza containing a Tcl bare word with an interior
   quote (`set x a"`) with the equivalent braced word. Record tmsh's file boundary
   and, where accepted, the executed event value separately. The native editor and
   tree-sitter readers disagree on boundaries; the appliance result is pending.
```


## What the answers mean

The configuration reader bounds a rule by braces only; an interior quote in a bare word is plain data, as in Tcl. An editor reader should not pair it. The APL reader bounds a `tcl { }` callback with Tcl brace rules; choice options are newline-split, not list-split; an `optional` expression is APL and cannot hold Tcl.

## Still open

Nothing for 21.x.
