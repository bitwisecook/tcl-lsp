# #2452 — W240–W242 read a literal bound and step only

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

## Change (branch `claude/group10-2452`, commit aebf90aa on rust 0f9271d8)

`analyser/bounds_checks.rs`: the loop's bound and step are read as `PlanInteger`s — a literal, or a word the
lattice proves at the header (`plan_increment`, `parse_simple_for_cond`) — instead of literal text only, so a
proven `set n 10; for {set i 0} {$i < $n} {incr i $step} …` settles W240/W241/W242 as the literal form does.
Test `value_transfers_cli.rs::diag_reads_a_proven_loop_bound_and_step`; docs `sccp-core-analyses.md`,
`value-transfers-migration.md` row, W241 KCS.

## Pending

Red-first through `tcl diag`, settled LSP, tcl-compiler and tcl-cli suites, `make rust-check`, `make prep-pr`, PR.
