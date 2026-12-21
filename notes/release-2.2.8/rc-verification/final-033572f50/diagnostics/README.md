# Final RC CLI and settled LSP diagnostics

Run `python3 prepare.py` to reconstruct the fixture tree from the saved issue bodies, committed audit fixtures and pinned upstream source paths. The fixture tree can also be reused directly. Run `python3 replay.py` after the release CLI and server have both been built at `033572f50`.

Each diagnostic comparison checks the selected code and position in CLI output and settled LSP output. #940 checks the complete shimmer-diagnostic multiset at each archived surface and profile. Raw probe JSON and the comparison summary are written separately. Fresh-binary verification is enforced on every run. The runner updates #2117 and #2576 expectations from the final inventory rather than retaining historical gaps. The two #2555 controls keep distinct W103 and T100 expectations on Tcl 8.4.

The #2286 positive control is reconstructed as a three-line source with a direct missing-variable read. The reporter's four original examples and both pinned full upstream files are exercised separately.

The main diagnostic receipt includes the corrected five-profile replay for #2286 case 2. The first pass extracted its quoted test body without the surrounding `package require tcltest` and `namespace import ::tcltest::*` from the pinned report-date test file. That bare snippet warned on `pdata` in all five profiles. With the actual import context restored, all five CLI/LSP comparisons passed. The two pinned full upstream files also passed as written. Both first-pass and corrected raw probes are retained. Extract `fixtures.tar.gz` for an offline rerun.
