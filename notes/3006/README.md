# #3006 settle marker and peer-cancelled completion (C73, C100)

[PR 3243](https://github.com/bitwisecook/tcl-lsp/pull/3243), head `2bf1fae27`, base `1f5eb3ea6`. Not merged: held until after 2.2.8.

- **C73 before:** `tcl_probe.py lsp diagnostics FILE --settle --require-fresh` timed out after 15 s on all five files here.
- **C73 after:** all five settle. `bad.conf` gives BIGIP6002, `clean.conf` gives BIGIP6008 and BIGIP6013, `bad.apl` gives IAPP7003, and `clean.apl` and `empty.scf` give none. Use `--language-id tcl-bigip`, or `tcl-apl` for `.apl`.
- **C100:** `substitution_completion_retries_a_peer_cancelled_by_pending_write` returns the wrong `scan` item on the base and passes with the retry.
- **Suite:** `cargo test --no-fail-fast -p tcl-lsp-server` passes 2,637 tests. `make rust-check` and `make prep-pr` pass.
- **Review:** an independent review, by reading only, found no defects. It noted one older gap: if the analyser worker panics, the run ends with no publication and no timing line, so a settle wait times out.
