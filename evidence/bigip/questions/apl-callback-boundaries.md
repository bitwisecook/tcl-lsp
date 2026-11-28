# In an APL callback, does `[list {]} yes]` parse; and how does the config reader bound a quoted name with `{` and a rule word with an interior quote?

- **Status:** open
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 7
- **Waiting on it:** `BigIpExecutionContext::IAppPresentationTclCallback`; the native editor and tree-sitter configuration readers (they disagree on boundaries)
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

About 150 APL callback executions are on record (`evidence/tcl/bigip-apl-*.md`), but not these boundary cases.

## What is needed

Export, import and callback result for an optional expression containing `[list {]} yes]`, with a simple bracketed control; a disposable config with a quoted object name containing `{` followed by a sibling stanza; a rule stanza with `set x a"` against the braced form.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

None yet.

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

The answers speak for themselves; no interpretation beyond them.

## Still open

Everything: APL callbacks need the browser workflow in `scripts/dev/bigip-probes/name-patterns/apl.py`.
