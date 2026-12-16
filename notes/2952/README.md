# #2952 (C217): optimiser half

PR [#3047](https://github.com/bitwisecook/tcl-lsp/pull/3047) on `claude/vibrant-bell-rjvyhf`, head `dca381c6`, based on `rust` `e0ab8f2b`.

## Cause

`dynamic_names::scan_command` recorded a computed `VarWrite` target (`incr $n`, `incr ${name}($k)`) only as a write. A read-modify-write also reads the cell the name selects, so `may_read_by_name` stayed false. O126 then deleted `set a(x) 1`, and W211 called the store unused.

## Fix

A computed `VarWrite` target now also raises `reads` when the call's resolved traits include `READS_BEFORE_WRITE`. The traits come from `CommandRegistry::call_traits`, which covers subcommands, so `dict incr|set|lappend|append $n …` is included. A computed plain `set $n v` still raises only `writes`.

## Evidence

- Red on `7bd3ca66`: `cargo test -p tcl-cli --test value_transfers_cli_opt computed_name_read_modify_write_keeps_earlier_stores`. Under tclsh8.4 the rewrite `proc p {n} { ; puts [incr $n] }` exits 1 where the original prints `2`. With the fix it is green under 8.4–9.1, or 8.5–9.1 for the `dict` cases.
- [`replay.sh`](replay.sh) ran on a fresh debug build of `0ae641a7` over `notes/2822/follow-up/computed-{name,array,return}.tcl`. It covers 5 releases and 5 profiles (readability, standard, full, aggressive, default). All 75 rewrites match their original on stdout, stderr, exit status and the result through `source`. See [`replay-0ae641a7.txt`](replay-0ae641a7.txt). Before the fix, the same build printed `1` (8.5–9.1) or failed (8.4) for every computed-name and computed-array rewrite.
- `tcl_probe.py diag --require-fresh --show-suppressed` (tcl8.4, 8.6, 9.0, 9.1) and settled LSP (tcl9.0) no longer report W211 on the live stores. Both report only the existing W212 style hint.
- `cargo test -p tcl-compiler` (70 binaries), `make rust-check` and `make prep-pr` all exit 0. PR CI is all green.

## Not fixed here

The TclVM value-position half (`return [incr $name]` compiles `$name` as a local slot) is with chunk 13 (board Q03.1). #2952 stays open for it.

## Merged and replayed

PR #3047 merged at `rust` `c700a85c`. Clean debug build of `rust` `df34b7b4`, which contains the merge: [`replay.sh`](replay.sh) over the same three fixtures, 5 releases × 5 profiles, gives 75/75 rewrites matching the original on stdout, stderr, exit status and source result. `tcl_probe.py diag --require-fresh` (tcl8.4, tcl9.1) shows no W211, only the existing W212 hint. See [`replay-df34b7b4.txt`](replay-df34b7b4.txt). C217 is `partly fixed`: the TclVM half stays with chunk 13.
