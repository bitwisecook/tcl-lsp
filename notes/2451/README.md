# #2451 — W102 narrows a proven `subst` switch only when `subst` is a statement

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on the same fresh binary as notes/2427.

## Reproduction (`i2451.tcl`, `--dialect tcl8.6`, 1-based)

- Narrowed (correct): 1:47 statement `subst $opt $x`; 5:42 literal `set r [subst -novariables $t]`.
- Not narrowed (wrong): 2:54 `set r [subst $opt $x]`, 3:55 `return [subst $opt $t]`, 4:53 `puts [subst $opt $t]`.
- `i2451_more.tcl`: branch condition 1:52 and doubly nested 2:69, also not narrowed.
- 6:38, where the switch is a parameter, is not narrowed, which is correct.
- `i2451_runtime.tcl` on tclsh 8.4.20–9.1.0: `CMD $::v` for statement, `set` and `return` forms.

## Cause

`LatticeDriver::template_plans_in` (value_transfer.rs ~2256–2326) builds plans only for statement-level
`Statement::Call`. `emit_w102_template_plans` (security.rs) replaces the walk's W102 only where a plan exists. The SSA
already reads the proven version at the host (`assign-value r = [subst $opt $x]` uses `opt#1=const('-novariables')`).

## Planned fix

Build plans for lifted calls in statement words and terminators too, read at the host's uses minus
`written_before`, the rule `proven_substituted_word_value` already uses.

## Fix drafted (branch claude/group10-2451, commit on rust 0f9271d8; not yet built)

`LatticeDriver::template_plans_in` now also asks each command substitution in a statement's words (read at the
statement's uses minus `written_before`) and in the block's `return` value or branch condition (read at the exit
versions, lifted with the registry-only command surface), through one `template_plan` helper shared with the
statement-level call. `settled_statements` keeps a span's plan only when every block evaluating that word agrees
(rotated `for` conditions are evaluated twice). Tests: `value_transfer::tests::a_substituted_subst_call_records_its_template_plan`
(including a `[set o -nocommands][subst $o …]` negative), `w102_narrows_a_proven_switch_in_a_command_substitution`,
CLI `diag_reads_a_proven_subst_switch_in_a_command_substitution` (tcl8.4–tcl9.1, rows 1:47 … 6:38). Docs: migration row and
pass-fact ownership matrix.

## Validation (branch head b9ddda42 on rust cbf5aa4a)

- Red first (rust's `value_transfer.rs` + `sccp.rs` on the head): `cargo test -p tcl-cli --test cli
  diag_reads_a_proven_subst_switch_in_a_command_substitution` exit 101, tcl8.4 left
  `[(1,47,true),(2,54,false),(3,55,false),(4,53,false),(5,42,true),(6,38,false)]` (`red-test.log`); fresh CLI
  (`--dialect tcl8.6`) and settled LSP: unnarrowed `[cmd] and $var` W102 at 2:54, 3:55, 4:53 (`i2451.tcl`) and 1:52,
  2:69 (`i2451_more.tcl`) (`red-probes.log`).
- Green: test passes (`green-test.log`); both surfaces narrow every proven form to `[cmd]` + `-nocommands`, 6:38
  (parameter switch) keeps every kind (`green-probes.log`).
- tclsh 8.4.20–9.1.0: `oracle.log` (statement, assigned, return) and `oracle_more.log` (argument, condition, nested
  `string length`, and `[set o -nocommands][subst $o $t]` → `-nocommands[cmd] VAR`).
- `cargo test -p tcl-compiler` exit 0 (10529 passed, 6m25s); `cargo test -p tcl-cli` exit 0 (352 passed, 12m34s).
- First `make rust-check` failed on `cargo fmt` only (cli.rs, value_transfer.rs); after `cargo fmt --all` and amend,
  `make rust-check` exit 0 (6m06s), `make prep-pr` exit 0 (3m18s), clean tree.

PR [bitwisecook/tcl-lsp#2865](https://github.com/bitwisecook/tcl-lsp/pull/2865).

2026-12-09 03:1x: #2821 (serde off the yanked 1.0.229) merged into rust at 03:08Z; merged rust c15ee09e into the PR branch (no rebase), PR #2865 head 9ee8fad2.
