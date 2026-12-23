# #3006 settle marker and peer-cancelled completion (C73, C100)

[PR 3243](https://github.com/bitwisecook/tcl-lsp/pull/3243), merged as `569b1f540` (head `0cd21e463`, the same patch as the gated `b07313368`).

**Merged replay:** [verified](https://github.com/bitwisecook/tcl-lsp/issues/3006#issuecomment-7999995241) on a from-scratch build of `569b1f540`. All five files settle in about 2 s with the diagnostics below, and the C100 test passes.

- **C73 before:** `tcl_probe.py lsp diagnostics FILE --settle --require-fresh` timed out after 15 s on all five files here.
- **C73 after:** all five settle. `bad.conf` gives BIGIP6002, `clean.conf` gives BIGIP6008 and BIGIP6013, `bad.apl` gives IAPP7003, and `clean.apl` and `empty.scf` give none. Use `--language-id tcl-bigip`, or `tcl-apl` for `.apl`.
- **C100:** `substitution_completion_retries_a_peer_cancelled_by_pending_write` returns the wrong `scan` item on the base and passes with the retry.
- **Suite:** `cargo test --no-fail-fast -p tcl-lsp-server` passes 2,637 tests. `make rust-check` and `make prep-pr` pass.
- **Review:** an independent review, by reading only, found no defects. It noted one older gap: if the analyser worker panics, the run ends with no publication and no timing line, so a settle wait times out.
- **CI:** the first head failed `did_change_configuration_applies_inline_settings` on its 10-second limit. The test loads every bundled pack and does not reach this fix. On an unoptimised build with 16 copies at once, 16 of 16 runs hit 10 seconds and 16 of 16 pass with 60. `b07313368` raises the limit, and CI passes.
