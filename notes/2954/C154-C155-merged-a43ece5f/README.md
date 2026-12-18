# #2954 C154 and C155: clean-build replay of PR #3151 at `rust` `a43ece5f`

The build is clean: target directory removed, then `tcl` and `tcl-lsp-server` built at detached `a43ece5f`. Probes used `tcl_probe.py diag --require-fresh --oracle --code W230` on tcl8.4, 8.5, 8.6, 9.0 and 9.1, plus settled LSP. Witnesses are in [witnesses/](witnesses).

| Witness | tclsh | Before (`f8ff63d6`) | Now (CLI, 5 releases) | Settled LSP |
|---|---|---|---|---|
| C154 `puts {[lindex $l $i]}` after a loop to 5 | prints the text | W230 3:1 | no W230, AGREE_CLEAN ×5 | 0 |
| C155 `set i 5; lappend out [set i 0] [lindex $l $i]` | `0 a` | W230 3:1 | no W230, AGREE_CLEAN ×5 | 0 |
| C155 `puts [set i 0] [lindex $l $i]` after the loop | channel error, unrelated to the index | W230 3:1 | no W230 | 0 |
| `puts [set i 5][lindex $l $i]`, one word (b3) | `0a` | none | none, AGREE_CLEAN ×5 | 0 |
| Control: `puts [lindex $l $i]` (ctl1) | empty | W230 3:1 | W230 3:1 ×5 | W230 |
| Control: quoted `puts "x [lindex $l $i]"` (ctl2) | `x ` | W230 3:20 | W230 3:20 ×5 (proven-word path) | W230 |
| Known limit: `set i 0; lappend out [set i 5] [lindex $l $i]` (ctl3) | `5 {}` | none | none (silent, not wrong) | 0 |

The unit tests `a_braced_word_or_an_earlier_words_write_is_no_index_read_2954`, `a_loop_exit_index_is_read_wherever_the_word_sits` and `a_nested_index_reads_the_proven_container`, and the CLI test `diag_interval_w230_reads_only_substituted_words_in_order_2954`, pass on the merge ([tests.txt](tests.txt)).
