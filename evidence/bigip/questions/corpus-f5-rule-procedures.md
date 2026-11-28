# How do partition-qualified rule-procedure calls, computed targets, argument prefixes, lifetime and storage behave (the `corpus-f5-*` and wild-pattern questions)?

- **Status:** partly answered (16 of 50 exact; 34 blocked by F5 capability)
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Cross-partition: with `proc p` in `/Common/bnc_prov` and `/TenantA/bnc_prov`, a relative `bnc_prov::p` (literal or computed) from a rule attached to a `/TenantA` virtual server selects `/TenantA/bnc_prov` whether the calling rule is in `/TenantA` or `/Common`; `/Common/bnc_prov::p` and `/TenantA/bnc_prov::p` are exact; bare `p` (not in the caller) and `TenantA/bnc_prov::p` are `proc p not found`. Relative rule names follow the virtual server's partition, as pool names do. | [corpus-cross-partition-call](../../tcl/bigip-bq-corpus-cross-partition-call.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `corpus-f5-rule-path`, `corpus-f5-computed-target` and `corpus-f5-rule-lifetime` in `/Common`: see the F5-N11 cross-rule answers (computed targets bind at run time, literal ones at attach; replacing the provider applies to the next request). `corpus-f5-storage-context`: see F5-N13. | [n11-call-computed-targets](../../tcl/bigip-bq-n11-call-computed-targets.md) · [n11-call-provider-lifetime](../../tcl/bigip-bq-n11-call-provider-lifetime.md) · [n13-static-across-rules](../../tcl/bigip-bq-n13-static-across-rules.md) |

All evidence files for this question:

- [corpus-cross-partition-call](../../tcl/bigip-bq-corpus-cross-partition-call.md)
- [n11-call-computed-targets](../../tcl/bigip-bq-n11-call-computed-targets.md)
- [n11-call-provider-lifetime](../../tcl/bigip-bq-n11-call-provider-lifetime.md)
- [n13-static-across-rules](../../tcl/bigip-bq-n13-static-across-rules.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/patterns/corpus-f5-questions.md`:

```markdown
# Corpus F5 naming questions

Source coordinates, exact revisions and file/range hashes are in
[sites.json](sites.json), `corpus-f5-partition-call` and
`corpus-f5-sideband-call`. Both are actual procedure-body calls to
partition-qualified rule procedures; commented introductory examples were not
counted. No BIG-IP input has been accepted or run for this supplement.

The maintained [wild-pattern F5 bundle](f5/README.md) maps these five
questions and every portable corpus/Wiki case to separate context records in
[questions.json](f5/questions.json). Use its
answer template, together with
[the existing appliance request](../f5/REQUEST.md).
Give these observations stable IDs prefixed `corpus-f5-` and retain exact
materialised rule definitions, attachments, input, version/build/hotfix,
context, compile/load results, runtime results and error/return options.

| ID | Semantic question | Controls and near misses |
| --- | --- | --- |
| `corpus-f5-rule-path` | For a known procedure in a separately installed rule, how do `/partition/rule::proc`, `rule::proc` and a bare local procedure resolve through `call`? Which partition/current rule determines the relative cases? | Same procedure spelling in two rules and partitions; explicit qualified and bare local controls; absent rule versus absent procedure. Keep device object names isolated using the main protocol. |
| `corpus-f5-computed-target` | Does a dynamically built `call` target preserve the same object/procedure identity as its literal spelling? | Build exact target bytes with `set`/list-safe construction; observe compile rejection separately from runtime lookup; unknown target must not be tested only as a literal load-time failure. |
| `corpus-f5-prefix-arguments` | How are fixed and expanded arguments passed to a rule procedure, especially one argument containing spaces, braces or namespace separators? | Literal argument, list-built prefix/expansion where accepted, deliberately space-joined near miss; feature availability and syntax acceptance are separate observations. |
| `corpus-f5-rule-lifetime` | What fixes the binding: compilation, rule attachment, or each runtime call? What happens after replacing or detaching the target rule in a controlled disposable configuration? | Capture old/new implementations and exact administrative operation; use the main protocol's permitted isolation and cleanup. Do not change existing application objects to obtain this answer. |
| `corpus-f5-storage-context` | Do caller local, `static::` and rule/procedure qualified variable spellings address different storage contexts during `call`? | Distinct sentinel values, read/write pairs and independent connections where required. Treat TMM instance/connection lifetime as context, not a C Tcl namespace assumption. |

The JSON source uses `/json/test/json::json_get`; the sideband source uses
`/Common/simple_sideband::request`. These are motivating public examples,
not names to deploy on the appliance. The administrative rule object path is
a separate identity axis from the procedure's Tcl component. Record which
part of the path is a BIG-IP object and whether namespace operations can
observe any part of the procedure lookup; do not assume ordinary C Tcl
namespace behaviour.

[Latest Jim observations](jim-results-5bac7c9/README.md) cover the portable
reductions, retaining setup failures and different APIs explicitly. A rejected
input cannot answer a later lookup; a mock implementation supplies no oracle
result. See the [catalogue](README.md) for provider-specific outcomes.
```


## What the answers mean

Reconciled on 2026-11-28: `questions.json` now carries `exact_existing_answer` for 11 of the 50 questions (alias-prefix-lifetime, computed-binding-mutation, computed-qualified, factory-body-near-miss, finite-factory, frame-wrapper, frame-wrapper-near-miss, keyed-variable-link, list-prefix, namespace-captured-prefix, string-prefix-near-miss), each with its evidence paths; every context row's dangling `answer_record` became an `evidence` list (old value under `legacy_record`). The other 39 stay null with a note: the 25 Wiki programs and `tcltest-shared-lifecycle` fail setup in every F5 context (`tcltest` cannot load: `can't read "debug"` in scriptd, no package in TMM), `ensemble-prefix-map` hits `bad option "ensemble"`, the two TclOO cases hit `invalid command name "oo::class"`, and (owner decision 2026-11-28) the five `corpus-f5-*` rows now take `app3`'s reached TMM runs as the answer, with the old status kept as `previous_status`.

## Still open

The 34 questions blocked by F5 capability (no `tcltest`, no ensembles, no TclOO) have no F5 answer to give; nothing else for 21.x.
