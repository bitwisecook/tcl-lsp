# Replay of chunk 06's issues after PR #3544 merged

`rust` `ea9518b66edb38d5e61cfd50f00a14c8c1ff35e5`, built from a clean checkout into an empty target directory (Rust 1.101.0, `tcl 0.1.0+gea9518b6`).

- `replay.py BINDIR PROBE` runs 30 cases for #2994, #2956, #2993, #3007, #3139 and #3224. A rename is applied, and the program has to print the same under tclsh 8.6 and 9.0. W127 has to appear exactly where tclsh 9.0 rejects the property.
- `replay.txt` is the merged build: 30 of 30 right.
- `before.txt` is `efd65ec117`, an older `rust` without the change: 13 of 30 right, and every issue has at least one failure.

Definition on a method of a registry class (#3139) is covered by the test `definition_of_a_registry_class_method_reaches_its_source_3139`, not by this script.

Still open, in #3539: loops that put a name together from the list word or define it in several namespaces, and ensemble calls in a body whose file is sourced by the file that creates the ensemble.
