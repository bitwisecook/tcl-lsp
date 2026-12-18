# Standalone runtime braced variable read

The eight native Tcl pins agree that `${a(z)}` reads array element `z`,
`${a($k)}` reads the literal element `$k`, and `${n}(z)` substitutes the
scalar `n` and appends the written `(z)`. The reduction holds from Tcl 8.4.20
through 9.1.0. [Fixture](runtime-braced-ref.tcl) · [Native results](runtime-braced-native.tsv)

The shared source parser intentionally keeps the name inside `${…}` as one
spelling with no source-level substituted index. The standalone runtime
uses that spelling as the variable base for reads and their traces. It
needs the resolved-name split at lookup time for an embedded literal array
index. `tcl_syntax::naming::split_element_ref_bytes` already owns the split.
Keep the suffix outside the braces separate and retain literal `$` and
brackets inside the index. The shared `variable_reference_words` fixture
already reproduced the failure on both commits. [Parity output](runtime-parity-baseline.txt)

The operator authorised a separate prerequisite PR. The new trace regression
failed at `4cecca7a4`, then passed at `a44f50baa`. The latter also passed all
1,064 libtommath-enabled runtime tests, including the shared parity suite,
and all 872 tests without libtommath.
The regression covers a whole-word read, a mixed word, `subst`, a read nested
in another index, and the callback's literal element name. All eight native
pins agreed. [Trace fixture](runtime-braced-trace.tcl) ·
[Native traces](runtime-braced-trace-native.tsv) · [Local regression results](runtime-prerequisite-tests.txt)

Both pre-PR gates passed on `a44f50baa`, including all 30 Rust smoke tests.
[Prerequisite PR #3182](https://github.com/bitwisecook/tcl-lsp/pull/3182) ·
[Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50274970749) ·
[Exact-head review](https://github.com/bitwisecook/tcl-lsp/pull/3182#issuecomment-7837509095)
