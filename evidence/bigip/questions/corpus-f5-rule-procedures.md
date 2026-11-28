# How do partition-qualified rule-procedure calls, computed targets, argument prefixes, lifetime and storage behave (the `corpus-f5-*` and wild-pattern questions)?

- **Status:** partly answered (11 of 50 exact; 39 blocked by F5 capability)
- **Asked by:** `experiments/name-handling/patterns/corpus-f5-questions.md`; `experiments/name-handling/patterns/f5/questions.json` (50 questions)
- **Waiting on it:** the corpus/Wiki pattern catalogue and its F5 answer records
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`questions.json` marks every `exact_existing_answer` null; its `answer_record` pointers name `experiments/name-handling/patterns/f5/answers/<run>/records.json`, which is not in the checkout.

## What is needed

A canonical answer per question and context, from the existing evidence or a new run.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-10-12 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall, APL, stock | Evidence exists for the 15 authored reductions and 25 Wiki programs in all eight contexts (runs `exact1/2`, `aplexact1`, `aplwiki1`, `pat1/3`, `stock2/3`). The five `corpus-f5-*` IDs have TMM attempts that were reached (`app3`, `native1`, `native2`) and `nativecap1` tmsh/stock attempts (`invalid command name call`). | `evidence/tcl/bigip-log-nh20261012app3-*`, `…native1-*`, `…native2-*` |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `call /Common/RULE::proc` and `call RULE::proc` reach a rule's proc; `call` cannot reach a proc created at run time. | [rule-proc-home](rule-proc-home.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `corpus-f5-rule-path`, `corpus-f5-computed-target` and `corpus-f5-rule-lifetime` in `/Common`: see the F5-N11 cross-rule answers (computed targets bind at run time, literal ones at attach; replacing the provider applies to the next request). `corpus-f5-storage-context`: see F5-N13. | [n11-call-computed-targets](../../tcl/bigip-bq-n11-call-computed-targets.md) · [n11-call-provider-lifetime](../../tcl/bigip-bq-n11-call-provider-lifetime.md) · [n13-static-across-rules](../../tcl/bigip-bq-n13-static-across-rules.md) |

All evidence files for this question:

- [n11-call-computed-targets](../../tcl/bigip-bq-n11-call-computed-targets.md)
- [n11-call-provider-lifetime](../../tcl/bigip-bq-n11-call-provider-lifetime.md)
- [n13-static-across-rules](../../tcl/bigip-bq-n13-static-across-rules.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/patterns/corpus-f5-questions.md`:

```markdown
# Corpus F5 naming questions

Moved on 2026-11-28 to [`evidence/bigip/questions/corpus-f5-rule-procedures.md`](../../../evidence/bigip/questions/corpus-f5-rule-procedures.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../evidence/bigip/README.md)).
```


## What the answers mean

Reconciled on 2026-11-28: `questions.json` now carries `exact_existing_answer` for 11 of the 50 questions (alias-prefix-lifetime, computed-binding-mutation, computed-qualified, factory-body-near-miss, finite-factory, frame-wrapper, frame-wrapper-near-miss, keyed-variable-link, list-prefix, namespace-captured-prefix, string-prefix-near-miss), each with its evidence paths; every context row's dangling `answer_record` became an `evidence` list (old value under `legacy_record`). The other 39 stay null with a note: the 25 Wiki programs and `tcltest-shared-lifecycle` fail setup in every F5 context (`tcltest` cannot load: `can't read "debug"` in scriptd, no package in TMM), `ensemble-prefix-map` hits `bad option "ensemble"`, the two TclOO cases hit `invalid command name "oo::class"`, and the five `corpus-f5-*` rows keep status `unavailable` although their declared input (`app3`) was reached in TMM; the notes summarise what `app3` measured.

## Still open

The five `corpus-f5-*` rows: decide whether `app3`'s reached TMM runs count as the answer (their row status says `unavailable`); the `aplcap1` APL rows (no evidence file; a prepared `__tcl_lsp_probe_nh20261012aplcap1` template is still on the appliance, waiting for the browser step); cross-partition `call` with the same proc tail in two partitions.
