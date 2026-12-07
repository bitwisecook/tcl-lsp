# How do partition-qualified rule-procedure calls, computed targets, argument prefixes, lifetime and storage behave (the `corpus-f5-*` and wild-pattern questions)?

- **Status:** partly answered (16 of 50 exact as shipped; 22 more answered in cli, iApp and iCall with scriptd's native `proc` restored; 12 blocked)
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
| 2026-12-07 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall, TMM, stock | In cli, iApp implementation and iCall, `::proc` is a Tcl procedure (`_OnProcDefine $name; _proc $name $arglist $body; trace add execution $name enter _OnProcExecEnter; trace add execution $name leave _OnProcExecLeave`) and `::_proc` is the native command. A bare `proc bnc6_inner` inside `namespace eval ::bnc6_ns` creates `::bnc6_inner`; `proc ::bnc6_ns::x` and `proc bnc6_ns::x` both create `::bnc6_ns::x`. After `rename ::proc ::bnc6_f5_proc; rename ::_proc ::proc` the bare form creates `::bnc6_ns::bnc6_inner` (no traces) and `bnc6_ns::x` fails `unknown namespace`, as in stock Tcl. TMM and on-box `tclsh8.4`/`tclsh8.5` have no `::_proc`; `::proc` is native there. | [wrapper-cli](../../tcl/bigip-bq-nativeproc-wrapper-cli.md) · [wrapper-iapp](../../tcl/bigip-bq-nativeproc-wrapper-iapp.md) · [wrapper-icall](../../tcl/bigip-bq-nativeproc-wrapper-icall.md) · [wrapper-tmm](../../tcl/bigip-bq-nativeproc-wrapper-tmm.md) · [tmm-repair](../../tcl/bigip-bq-nativeproc-wrapper-tmm-repair.md) · [wrapper-tclsh84](../../tcl/bigip-bq-nativeproc-wrapper-tclsh84.md) · [wrapper-tclsh85](../../tcl/bigip-bq-nativeproc-wrapper-tclsh85.md) |
| 2026-12-07 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall, **native `proc` restored** (not as shipped) | Run `nativeproc1`: the `exact1` hosted cases unchanged, with a prelude that restores the native `proc` and a postlude that puts the wrapper back. `tcltest` 2.2.8 loads in all three contexts. 21 Wiki tests PASS in every context (prefix-1, prefix-3, code-1 to code-6, factory-1/2, alias-1/2, rename-1, upvar-1 to upvar-4, variable-1, global-1, autoload-1, unknown-1); 9 are SKIPPED by their constraints (prefix-2 `tcl85`, code-7 `noAunt`, oo-1 to oo-7 `tcloo`); `tcltest-shared-lifecycle` returns `{{a b} {a b}} 0`. iApp gave the same result on both executions (create, `execute-action`). Every verdict matches on-box `tclsh8.4` under the same harness. | `evidence/tcl/bigip-bq-nativeproc1-{cli,iapp,icall}-<case>.md` (93 files), e.g. [cli upvar-2](../../tcl/bigip-bq-nativeproc1-cli-wiki-upvar-2.md), [iapp upvar-2](../../tcl/bigip-bq-nativeproc1-iapp-wiki-upvar-2.md), [icall upvar-2](../../tcl/bigip-bq-nativeproc1-icall-wiki-upvar-2.md), [cli tcltest-shared-lifecycle](../../tcl/bigip-bq-nativeproc1-cli-tcltest-shared-lifecycle.md) |
| 2026-12-07 | 21.1.0.1 build 0.0.26 | stock `tclsh8.4` (control) | Same `nativeproc1` harness, no prelude: the same 21 PASS, 9 SKIPPED and `{{a b} {a b}} 0`. | `evidence/tcl/bigip-bq-nativeproc1-tclsh84-<case>.md` (31 files), e.g. [upvar-2](../../tcl/bigip-bq-nativeproc1-tclsh84-wiki-upvar-2.md) |
| 2026-12-07 | 21.1.0.1 build 0.0.26 | cli, as shipped (control) | Same harness, no prelude: `wiki-upvar-1` setup fails `can't read "debug": no such variable`; `tcltest-shared-lifecycle` operation fails the same way. That matches `exact1` and is still the as-shipped answer. Later iApp and iCall executions see no tcltest, the F5 `proc` wrapper and none of the case names. | [noprelude upvar-1](../../tcl/bigip-bq-nativeproc1-cli-noprelude-wiki-upvar-1.md) · [noprelude tcltest-shared-lifecycle](../../tcl/bigip-bq-nativeproc1-cli-noprelude-tcltest-shared-lifecycle.md) · [after-iapp](../../tcl/bigip-bq-nativeproc-after-iapp.md) · [after-icall](../../tcl/bigip-bq-nativeproc-after-icall.md) |

All evidence files for this question:

- [corpus-cross-partition-call](../../tcl/bigip-bq-corpus-cross-partition-call.md)
- [n11-call-computed-targets](../../tcl/bigip-bq-n11-call-computed-targets.md)
- [n11-call-provider-lifetime](../../tcl/bigip-bq-n11-call-provider-lifetime.md)
- [n13-static-across-rules](../../tcl/bigip-bq-n13-static-across-rules.md)
- [nativeproc-wrapper-cli](../../tcl/bigip-bq-nativeproc-wrapper-cli.md), [-iapp](../../tcl/bigip-bq-nativeproc-wrapper-iapp.md), [-icall](../../tcl/bigip-bq-nativeproc-wrapper-icall.md), [-tmm](../../tcl/bigip-bq-nativeproc-wrapper-tmm.md), [-tmm-repair](../../tcl/bigip-bq-nativeproc-wrapper-tmm-repair.md), [-tclsh84](../../tcl/bigip-bq-nativeproc-wrapper-tclsh84.md), [-tclsh85](../../tcl/bigip-bq-nativeproc-wrapper-tclsh85.md)
- [nativeproc-after-iapp](../../tcl/bigip-bq-nativeproc-after-iapp.md), [nativeproc-after-icall](../../tcl/bigip-bq-nativeproc-after-icall.md)
- `bigip-bq-nativeproc1-<context>-<case>.md` for context `cli`, `iapp`, `icall`, `tclsh84` (31 cases each: the 30 Wiki selections and `tcltest-shared-lifecycle`) and `cli-noprelude` (`wiki-upvar-1`, `tcltest-shared-lifecycle`)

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

2026-12-07: the tcltest failure is not a missing capability. scriptd's `proc` is a Tcl wrapper that runs in `::`, so a bare `proc name` inside `namespace eval` defines `::name`, not `ns::name`. tcltest defines its commands that way, so it loads only partly (`can't read "debug"`). With the native command put back, tcltest loads and the 30 Wiki selections and `tcltest-shared-lifecycle` behave in cli, iApp and iCall as they do in on-box `tclsh8.4`: 21 pass, 9 are skipped by constraints that are false in 8.4.6 (`tcl85`, `noAunt`, `tcloo`), and `tcltest-shared-lifecycle` gives `{{a b} {a b}} 0`. The skips are not results. Read these as answers for the scriptd interpreter with the native `proc` restored, which F5 code as shipped never gets. For code as shipped the `exact1` answer stands: tcltest does not load. `exact_existing_answer` in `questions.json` stays null for these questions, because its README says an adaptation (here a changed host `proc`) cannot fill the exact answer. The runs are listed there as `adaptation_evidence` per context.

The wrapper also matters for the LSP's namespace model in the scriptd contexts: a bare `proc` in a `namespace eval` body defines a global command, and `proc ns::x` written inside `namespace eval ns` resolves from `::`, so it defines `::ns::x` where stock Tcl would fail with `unknown namespace`. Every procedure defined this way carries `enter`/`leave` execution traces (`_OnProcExecEnter`/`_OnProcExecLeave`, which are commands, not procs). TMM's `proc` is native, as is stock `tclsh`'s.

## Still open

- As shipped, 34 questions still have no F5 answer: the 30 Wiki selections and `tcltest-shared-lifecycle` (tcltest does not load), `ensemble-prefix-map` (`bad option "ensemble"`), and the two TclOO cases (`oo::class` absent).
- With the native `proc` restored: 9 Wiki selections are constraint skips in 8.4.6 (`wiki-prefix-2`, `wiki-code-7`, `wiki-oo-1` to `wiki-oo-7`) and cannot be answered in these interpreters.
- `iapp-apl` was not rerun with the prelude. The earlier APL runs needed the Configuration Utility rendered in a browser, and the `bq` driver has no APL runner.
- TMM stays blocked: TMM has no tcltest package.
