# Tcltest caller-frame body from a positional resolver

The exact regression-only revision `bfe25339` reports W210 for `found` after the dictionary callback sets it. The reviewed PR head `c1a5f95c` skips that script because it has a resolved body role without a clause grammar or frame-effect script range. [Review](https://github.com/bitwisecook/tcl-lsp/pull/3066#discussion_r4954882067) · [Fail-first compiler test](fail-first-bfe25339.log)

The native Tcltest script passes all five tests on each of Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0. It covers the successful body write, an earlier true read, a true read after explicit unbinding, a missing by-name dictionary argument and a true read inside the dictionary body. Tcl 8.4.20 has no dictionary command, verified separately. [Native fixture](resolver-body.test)
