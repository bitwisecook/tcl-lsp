## Summary

Addresses #3369, #3394 and #3393 (each is closed after the merge is replayed). All three are the same fault: a call reaches code that may read, write or unset the caller's variables, and the optimiser removed or folded stores across it.

- **#3369** A procedure that runs a command whose name is computed (`$c 1 {…}`) may be running `uplevel` or `upvar`. Its summary now records that, also through the procedures it calls (`UpvarInfo::computed_command`), and a call to it is marked as unseen code at the call site.
- **#3394** `my` gets the same mark where a method of the object may reach the frame. Where a method certainly reaches it, the existing barrier stays.
- **#3393** A command the registry marks `INVOKES_USER_PROC` (the iRules `call`) now resolves to the procedure its first argument names. A name the module does not hold (`call $p`, `call lib::p`) counts as unseen. An event also reads what its callees may read, so a `call` in a later event keeps the store.

### Effect elsewhere

- Tcllib 2.0, 648 files, against `rust` `3dcd25f30`: three rewrites in `practcl` and one in `math/decimal` are no longer made; each needs a call the module cannot prove safe. In `math/decimal` another sink of the same kind is made instead.
- 15 W211/W220 warnings are withheld in 7 files for the same reason. No warning is new.
- The scalar deletions of #3397 (`upvar 0`, `set $n`, `info vars` in a later event) no longer happen either. That issue stays open for its array warnings.

### Not covered

O121 and O122 on a procedure that calls itself through a computed command are left to #3308's branch, which has the check.

## Validation

- [x] I ran relevant tests/checks locally and listed the exact commands: `make rust-check`, `make prep-pr`, `cargo test -p tcl-compiler`, `cargo test -p tcl-cli`.
- `script_reads_cli_opt`: three new tests. The Tcl forms run on every release that has them, 8.4 to 9.1; the iRules forms are read from the optimised text and were not run on a BIG-IP.
- On `c77d2f0415`: `rust-check` and `prep-pr` pass; `tcl-compiler` 10,865 passed. The `tcl-cli` files added or changed since the full run: 162 passed, 1 failed. The failure is `an_operand_that_is_nan_keeps_its_error`, which fails wherever tclsh 8.4 is installed and is corrected in #3410.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [ ] Did this change alter a compiler fact contract? No: summaries gain facts, and existing ones keep their meaning.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HJF7a7bKRA1kFQWj9
