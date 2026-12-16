# C55 merged replay

Fresh TclVM and standalone builds at `32922c361806df1cb37cd803d4726a3040ca3a06` include [PR #2813](https://github.com/bitwisecook/tcl-lsp/pull/2813) at `51f75ee909`. Both products matched the original report, the [procedure and dynamic command count controls](compiled-repeat.tcl), and the maximum-size refusals on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. The subprocesses had a 2 GiB virtual-memory limit, core dumps disabled, and `LC_ALL=C.UTF-8`.

The [84 transcripts](results.jsonl) include 68 exact matches and ten documented native aborts in the overflow controls. Both Rust runtimes return their expected catchable size error in these cases. The six other differences are in the standalone archived `words.tcl` results. Tcl 8.5 and 9.x report different held-double error codes, and the 8.4 launcher abbreviates the expression error stack. The original report and count-limit controls match in both products.

The three existing `string_repeat` tests in `release_number_semantics_e2e` and `opcode_c_parity` passed under the same memory cap. The [temporary budget replay](budget-replay.rs) also passed. It runs hand-assembled `STR_REPEAT` in a `ModuleAsm` with each of the five release profiles and a six-byte VM value limit. Six bytes succeed. Eight bytes produce `value size limit exceeded`. To repeat this check, append the snippet to `rust/tcl-vm/tests/opcode_c_parity.rs` in a scratch checkout and run `cargo test -p tcl-vm --test opcode_c_parity string_repeat_c55_budget_replay`. [Test output](budget-test.log)

[Verification on #2127](https://github.com/bitwisecook/tcl-lsp/issues/2127#issuecomment-7774376987)
