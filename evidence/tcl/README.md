# Tcl execution evidence

One Markdown file per script that actually ran, with the environments it ran in
and what each one returned. The format is defined in
[tcl-execution-evidence.md](../../docs/design/contracts/tcl-execution-evidence.md).

BIG-IP files whose harness is shared link a [fixture](fixtures/README.md) and
record only what the case changes.

```sh
make check-tcl-evidence
python3 scripts/dev/extract-tcl-evidence.py evidence/tcl/<file>.md -o script.tcl
```

[Interpreter limit callbacks use the installing world](interp-limit-callback-installing-world.md) records the global callback entry observed on C Tcl 8.6.18 and 9.0.4.

[Thread script and result-variable worlds](thread-script-and-reply-worlds.md) records source-built Thread 3.0.4 on C Tcl 9.0.4.

[Guarded variable reads and hexadecimal conversion](guarded-variable-reads.md) records the covered branches, two genuinely undefined reads and the `%x` conversion on C Tcl 8.4–9.1.

[Jim Tcl procedure statics and object dispatch](jim-static-proc-and-object-dispatch.md) records repeated static-variable calls and a method dispatched through a constructor result.

[Taint callback positions](taint-callback-positions-run-scripts.md) shows that `after`, `namespace eval`, `trace`, `lsort -command`, `proc` bodies, `interp alias`, `switch -regexp` arms, command words and `exec {*}` run their words on Tcl 8.4–9.1.

[Taint code-sink heads and numeric results](taint-code-sink-heads-and-numeric-results.md) records `list`-built scripts choosing their command, list round-trips, and `-1` from `int`, `scan`, `string first` and `lsearch` read as an option.

[Taint design review: shape claims](taint-design-review-shape-claims.md) records the list, container, path, `format`, `regexp` and 9.1 `subst` facts behind design 393's review.

[A literal `string map` HTML escape](string-map-html-escape-single-pass.md) shows the five-character map is single-pass and keeps CR and LF, on Tcl 8.4–9.1 and Jim.

[Glob brackets have no negation](glob-bracket-has-no-negation.md) shows `string match {[!…]}` and `{[^…]}` match `!` and `^` rather than negating.

[Leading `|` in path-command results](path-result-lead-and-pipeline-open.md) records `file normalize`, `file join`, `file tail` and `list` against `open`'s pipeline selection on Tcl 8.4–9.1 and Jim.

[Channel callback protocols](channel-callback-protocols.md) records reflected-handler word counts, the `truncate` release boundary and a transform write-and-pop sequence.

[Inherited stdout transforms](item-14-stdout-observer-entry.md) record how a parent's channel callback can change later lookups in a fresh child on pinned Tcl 8.6, 9.0 and 9.1.

[Procedure body reflection through stdout](optimizer-c14-stdout-reflection.md) records equal numeric output and distinct reflected bodies for a power-to-shift rewrite on C Tcl 8.6, 9.0 and 9.1.

[Procedure body reflection at publication](constant-procedure-body-reflection.md) records distinct c13 and c14 bodies before the first procedure call on C Tcl 8.4–9.1.

[Procedure call elimination and command counts](constant-call-command-count.md) records equal output and distinct command counts when a caller sources the original and rewritten forms on C Tcl 8.6, 9.0 and 9.1.

[Constant write callback order](constant-write-observer-order.md) records which operations reach variable callbacks before rejecting a write on C Tcl 9.0 and 9.1.

[Thread send flag layouts](thread-send-flags-and-surplus-words.md) records combined flags, callback-prefix interpretation and ignored surplus result words in Thread 3.0.4.

[TclOO definition and method activations](tcloo-definition-and-method-activations.md) distinguishes immediate definition namespace entry from a later receiver method.

[TclOO object definition activation](tcloo-object-definition-activation.md) records the standard `::oo::objdefine` namespace separately from method entry.

[Procedure loop-completion conversion order](procedure-loop-completion-order.md) distinguishes direct loop-control errors from codes exposed by `return -code` on C Tcl 8.4–9.1.

[Channel modes and option values](channel-mode-and-option-values.md) records empty creation and event masks, direction-dependent translation checks and direction-independent EOF-character refusals on C Tcl 8.4–9.1.

[TclOO defaults and nested error frames](tcloo-defaults-and-nested-error-frames.md) records fresh superclass, absent-method and nested error reports on C Tcl 8.4–9.1.

[Jim source metadata round trip](jim-source-metadata-round-trip.md) records annotation and default metadata on pinned Jim.

[Jim source copy and line width](jim-source-metadata-copy-and-line-width.md) records copying, wide line narrowing and invalid integer errors.

[Class operations Tcl refuses](tcloo-refused-operations.md) records the message each release gives for the operations W159 reports, on C Tcl 8.6–9.1.
