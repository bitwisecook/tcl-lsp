# #2172 — group 11 receipts (standalone runtime)

Owner: group 11 agent (session_017u5g3JVd1qKpkKB6WB3owE). The TclVM subcases are for groups 2/12. These
notes cover the standalone runtime (`runtime/rust`).

## C rule (pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0)

`frames.tcl` (`out/`) and `endpoints.tcl` (`endpoints.c.txt`) pin the text that a deferred parse error's
`while executing`/`while compiling` frame quotes.

- 8.6, 9.0, 9.1: `source[commandStart ..= term]`. `term` is the innermost failing position:
  - the opening `"`, `{` or `[` of an unterminated word, even nested (`set y [list [list "a]]` →
    `set y [list [list "`);
  - the `{` of `${` and the `(` of an unterminated array index;
  - the first extra character after a close quote or brace (`set y "a"b`).
- 8.4, 8.5: `commandSize` bytes from the command start (`Tcl_ParseCommand` error path: the parse end, i.e. the
  end of the script). One byte less when `term` is the last byte (`TclEvalEx`/`TclCompileScript`). So
  `set y "a"b; puts hi` quotes the whole remainder, and `set y [` quotes `set y `.
- 8.4 labels a compiled body `while compiling` and adds `(compiling body of proc "p", line 1)`. The standalone
  runtime already matches the labels.

## Standalone base (79857da2)

`endpoints.sa-base.txt` (8.4, 8.6, 9.0 shown) and `out/sa-base-*`: the runtime always quotes the parsed command
range (`log_command_info`, `src[cmd.start..cmd.end]`). That differs on 8.6+ for every unterminated/nested
case. On 8.4/8.5 it differs for multi-command remainders and for a last-byte term. The extra-character rows
match 8.6+ only because the runtime's command ends at the extra character.

## Fix (product commit 254f87e86b, PR https://github.com/bitwisecook/tcl-lsp/pull/2817)

- `tcl_lexer::word_parts`: `ParseFault { message, term }` from `scan_var_ref_at`, `command_subst_close_at`,
  `error_inside_unterminated(_bracket)` and `close_quote_offset_bytes`; the innermost unclosed `[`, quote, brace,
  `${` or index `(` wins. `parse_fault_at` is the error-path entry. Test
  `a_fault_carries_the_innermost_construct_as_its_term`.
- `tcl_lexer::parse_cut`: `ParseCut.term` uses the fault's term inside `Parts` and array indices (an index's
  `[…]` body is placed from its own offset). Test `cut_term_is_the_innermost_failed_construct` (17 rows,
  `script[..=term]` = the C 8.6 quote).
- `tcl_dialect::TclVersion::parse_error_frame_end(term, script_len)`: the release rule above.
- Runtime: `eval_command` raises a parse error before `eval_words` and logs it through
  `log_parse_error_info` (`parse::parse_error_term` via `first_parse_cut`, then the release rule).
  `compile_84` passes the term to `tcl_registry::compile_84`, which logs with the 8.4 rule.
- TclVM: `compile_service::fatal_tail_frame` takes `profile.vm_runtime_version` and the same rule;
  `term_opens_the_named_construct` also accepts `${` and the index `(`.
- Vector `rust/tcl-vm/tests/data/tclsh_parity/parse_error_frames.{tcl,expect}` (copy: `parse_error_frames.tcl`),
  29 rows + eval / proc body / nested proc body / dynamic catch, each prefixed with `set p 1; ` (C164).
  `cmd_control_e2e::a_nested_failure_is_named_through_its_own_delimiter` (4 rows, C 8.6.18/9.0.5/9.1.0).

## Product replay

Builds from `ad097fb3` (base) and the candidate (`fix1`) with `build-2172.sh`: standalone `run_script`, engine
`tcl_runtime.wasm`, `tcl`, `tclvm`. Each `out-*` directory has `c-*` (oracle), `sa-*`, `wasm-*`, `vm-*`.

| script | sa-base | sa-fix1 | wasm-fix1 | vm-base | vm-fix1 |
|---|---|---|---|---|---|
| `parse_error_frames.tcl` (`out-pef`) | 5/5 differ | 0 | 0 | 5/5 differ | 0 |
| `frames.tcl` (`out-frames`) | 5/5 | 0 | 0 | 5/5 | 0 |
| `endpoints2.tcl` (`out-endpoints2`) | 5/5 | 0 | 0 | 5/5 | 5/5 (C164 only) |
| `endpoints.tcl` (`out-endpoints`) | 5/5 | 0 | — | 5/5 | 5/5 (C164 only) |

`endpoints*.tcl` put the malformed command first in an `uplevel` script, where the VM drops the
`("uplevel" body line 1)` frames on base and candidate alike (`vm-empty-prefix.tcl`, `out-vm-empty-prefix/`;
finding C164 for groups 2/12).

## Gates (one Cargo command at a time, `LANG=C.UTF-8`, `gates-2172.sh`)

- `cargo test --locked -p tcl-lexer`: 714 passed, 0 failed (9 binaries).
- `cargo test --locked -p tcl-dialect`: 208 passed, 0 failed.
- `cargo test --locked -p tcl-registry`: 1,469 passed, 0 failed.
- `cargo test --locked -p tcl-compiler`: 10,522 passed, 0 failed.
- `TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked -p tcl-vm --test tclsh_parity_e2e`: 2 passed.
- `cargo test --locked -p tcl-vm`: 1,751 passed, 0 failed (69 binaries).
- `cd runtime/rust && TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked --features engine`: 1,029 passed, 0 failed.
- `cargo xtask command-backing --check`: `OK: all 393 core registry commands declare a backing the WASM runtime bears out.`
- `make rust-check`: passed (7m07s). `make prep-pr`: passed (30 smoke tests).
