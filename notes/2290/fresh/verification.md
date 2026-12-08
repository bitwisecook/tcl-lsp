# Fresh CLI and editor reproduction

The binaries were built by the C88 gate in branch source 575c2335c. The only worktree change was the C88 package test fixture. There is no #2290 implementation difference from rust `210dfb2a6`. The tcl-probe JSON records the binaries, input timestamps and absence of freshness warnings. The exact source is Tclmeasure revision d1b9c601ac1c1bcd4f2f7ed51b117f52e75c08c3. Its separate full-runtime witness is in ../full.

Run `tcl_probe.py diag` on the exact and reduced files under both `--dialect tcl8.6` and `--dialect tcl9.0` with `--show-suppressed --require-fresh --json`. The reduced fixture also uses `--oracle`. Run `tcl_probe.py lsp diagnostics` for each file and release with `--language-id`, `--settle --scan-timeout 120 --require-fresh --json`. The JSON carries the executable paths from the explicit `--tcl-bin` and `--server-bin` flags.

Both diagnostic surfaces report W210 at 1-based 364:13 for data and 501:9 for type, with the published editor ranges starting at 0-based 363:12 and 500:8. The reduced positive controls are clean. The four reachable missing reads still emit W210 at 1-based 11:12, 18:12, 39:16 and 50:16.
