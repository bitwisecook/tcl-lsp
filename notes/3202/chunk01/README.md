# Narrowed #3205 candidate

PR #3205 head `17c402477` contains `rust` `fdeecbe76`. The two round-six
regressions failed on checkpoint `ccb2092a0`. The 19 focused Clay prefix
tests, all 553 analyser tests, `make rust-check`, and `make prep-pr`
passed. Prep-pr ran 30 smoke tests.

The [fresh candidate replay](candidate-17c402477.tsv) used
`tcl_probe.py lsp symbols --require-fresh` and the manifest-pinned
Tcl 8.6.18, 9.0.5 and 9.1.0. The decisive output is the manufactured
`W` class symbol. A direct definition after a possible loop definition
restores the symbol on all three releases. When a namespace path
selects a helper that errors before the global helper, Tcl stops and
the symbol stays absent on all three releases. A local helper installed
inside a namespace body that also modifies the path executes natively,
but the prefix walk abstains because that body does not establish a
proven command table. That case belongs with the existing post-RC
namespace remainder.

The direct redefinition and caught rename controls also ran on
Tcl 8.4.20 and 8.5.19. Native `namespace path` is available on 8.5
and later. The workspace/namespace-existence and the bound-script
unset-variable work remains on #3202, checkpoint `f561cd89c`
on `codex/2.2.8-01-3202-namespaces`.

[PR exact-head receipt](https://github.com/bitwisecook/tcl-lsp/pull/3205#issuecomment-7886736004)
[Issue handoff](https://github.com/bitwisecook/tcl-lsp/issues/3202#issuecomment-7886742140)
