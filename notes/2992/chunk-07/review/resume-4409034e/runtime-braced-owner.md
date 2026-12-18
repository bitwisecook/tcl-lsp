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
