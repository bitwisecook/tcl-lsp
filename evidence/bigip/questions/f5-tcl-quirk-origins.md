# Why does f5-tcl differ from stock Tcl where it was measured to (shift wrap, two-character `format %c`, the UTF-8 loader refusal, per-subcommand event checks, word operators in scriptd)?

- **Status:** answered on 21.1
- **Asked by:** the owner, 2026-11-28 ("ok, answer it all": reverse-engineering explanations for the measured anomalies)
- **Waiting on it:** the registry's per-release behaviour notes; tcl-lsp's choice between modelling a quirk as F5 behaviour or as stock 8.4.6
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Measured differences from stock Tcl were recorded but not explained. Knowing whether each is a stock 8.4.6 bug, an F5 addition, or a checker artefact tells the LSP whether to model it per dialect, per release, or as a loader rule.

## What is needed

For each quirk, the binary that carries it and the code or history that produces it.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | binaries and Tcl 8.4 history | Shift wrap and negative `%c` are stock 8.4.6 bugs fixed in 8.4.8 and 8.4.12; the word operators are an F5 addition in the shared core (TMM and scriptd, not libtcl8.4); the loader accepts every lone byte and every 4-byte sequence but refuses every complete 2- or 3-byte UTF-8 sequence before or inside a `when` block; per-subcommand event data is not in the shipped schema; scriptd's `proc` is a Tcl wrapper around `_proc` that adds execution traces, so relative proc names inside `namespace eval` land in `::`; the `namespace import` re-import error is stock 8.4.6 (fixed in 8.4.11); TMM alone ends a `$name` at the first non-ASCII byte. | [f5-tcl-quirk-origins-21.1](../f5-tcl-quirk-origins-21.1.md) · [scriptd-proc-wrapper-cli](../../tcl/bigip-bq-scriptd-proc-wrapper-cli.md) · [scriptd-proc-wrapper-tclsh84](../../tcl/bigip-bq-scriptd-proc-wrapper-tclsh84.md) |

All evidence files for this question:

- [scriptd-proc-wrapper-cli](../../tcl/bigip-bq-scriptd-proc-wrapper-cli.md)
- [scriptd-proc-wrapper-iapp](../../tcl/bigip-bq-scriptd-proc-wrapper-iapp.md)
- [scriptd-proc-wrapper-icall](../../tcl/bigip-bq-scriptd-proc-wrapper-icall.md)
- [scriptd-proc-wrapper-tclsh84](../../tcl/bigip-bq-scriptd-proc-wrapper-tclsh84.md)

## What the answers mean

Model shift and `%c` as 8.4.6 behaviour (they would change only with a newer core). Model the word operators as F5 additions available in every f5-tcl context. Model the UTF-8 refusal as a loader rule: a complete 2- or 3-byte character anywhere before the end of the last `when` block refuses the rule. In the tmsh, iApp and iCall dialects resolve a relative `proc` name against `::` regardless of `namespace eval`.

## Still open

The UTF-8 refusal mechanism (character versus byte offsets in the checker) is inferred from placement, not read from the decompiled checker.
