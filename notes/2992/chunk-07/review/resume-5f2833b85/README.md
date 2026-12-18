# C242 after the word-span performance merge

PR #3061 at `a431f00011743020615ab554bad573388ea8b1ca` syncs `rust` `5f2833b855e537b7b731caa0bee8540f604ac757` (#3185). All eight required checks and exact-head review passed on the preceding `e467b3e19` candidate. The incoming change affects five word-span and documentation files. A byte comparison across the two merge bases confirms the C242 patch is unchanged. The local gates on `8707c4e46` carry forward under Q05.5.

Freshly rebuilt `tcl` and `tcl-lsp-server` passed all four exact fixture profiles and all 13 control pairs via `tcl_probe.py --require-fresh`. The valid added key stays quiet and the restored call is still at CLI 13:34 and LSP 12:33. The Tcl 8.4 control reports W002. [Exact profiles](exact.txt) · [Controls](controls.txt)

[Previous green CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50293562250) · [New CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50299307609) · [Clean exact-head review](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7780647681)
