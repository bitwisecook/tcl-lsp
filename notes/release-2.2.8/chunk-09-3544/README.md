# Chunk 09: replay of #3544 on merged `ea9518b66`

Clean builds in fresh worktrees and target directories with Rust 1.101.0, `opt-level=1`:
the merge `ea9518b66edb38d5e61cfd50f00a14c8c1ff35e5` ("after") and its first parent
`4f4bd709a34dfd872e0ce9b3c6f6ec72866aa59e` ("before").

| Binary | SHA-256 |
|---|---|
| before `tcl` | `3522dd4fda1a6a2eb745ae19e10684be3be623ffc63d67e922de5ef37dd8275f` |
| after `tcl` | `5d97583655f976cd458c6e17f435adc31c10e115873dc5ab7940b228c1aec21d` |
| before `tcl-lsp-server` | `2e12c2c3d78e86cd9eba514bfa6e260844742d6ac9958f2caef30b35e7169501` |
| after `tcl-lsp-server` | `3f896f8b78552b92df3f0552dac7ea31595222fb8a930580881b307b312980cf` |

- `diag.txt`: `tcl diag --json` for `cases/` under Tcl 8.6 and 9.0 (positions 1-based), from `diag.py`.
- `lsp.txt`: the server on `packs/` and two of the cases (positions 0-based).
- `tclsh.txt`: Tcl 8.6.18 and 9.0.5 with Tcllib 2.0. No Tk was run.

| Issue | Result |
|---|---|
| #2299 | Pass: all 15 tests of `tcl-spectcl --test i6_security_floor` on the merged tree. No program's output changes. |
| #2453 | **Partly fixed.** Top level right; procedure, namespace, method and `global` cases still silent. |
| #2955 | **Partly fixed.** The false W210 on the formals is gone in the CLI and the server. For a definer inside a procedure body, `tcl diag` reports an absent name and the server does not, though it did before. |
| #2957 | Pass |
| #3012 | Pass |
| #3137 | Pass |
| #3138 | Pass |
| #3140 | Pass |
| #3255 | Pass: registry test `exact_completion_counts_the_words_after_the_options` on the merged tree. No program's output changes. |
