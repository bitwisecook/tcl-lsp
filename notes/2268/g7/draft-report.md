# #2268 draft: worktree /home/user/wt-2268 (branch g7-2268, not committed, not compiled)

## Root cause
The problem is in `rust/tcl-compiler/src/var_refs.rs:970` (old numbering), inside `scan_var_read_role_names`. It rebuilt each word from `SourceMap::token_text`, which strips the `$` and `[…]` wrappers. So `info exists a($k)` became `a(k)`, and `element_var_name` read that as a literal element `a(k)`. `collect_array_elems` then recorded `a(k)` as a known element, and `expand_uses` never fanned the read to `a(x)`. You can see the phantom name in the base binary's W210 text: "Variable 'a(k)' is read before it is set". The registry projection is not involved.

## Change
`scan_var_read_role_names` now spells each piece with `crate::segmenter::word_piece`, the segmenter's own spelling. `a($k)` becomes `a(${k})`, which names the array `a`. The SSA's existing array-read fan (`expand_uses`, `add_terminator_uses`) then makes every known element live. This is the rule `$a($k)` and `array get a` already follow. W211, W220 and O109/O126 all read the same def-use chains, so they agree without any W211-only case.

## Why it is sound
- It only adds reads, so it errs toward silence and keeping stores.
- Literal keys are unchanged.
- `${a($k)}` now keeps its literal key `$k`, which is more correct than before.
- Top-level statements already used this spelling and were already right.

## Shapes on base binary 79857da2 (tcl8.6)
- **False W211, fixed here:** `[info exists a($k)]` inside if/return/puts, `a(${k})`, `a([lindex x 0])`, `[set a($k)]`.
- **Already silent:** `$a($k)`, `set v $a($k)`, `array get/names/size`, `parray`.
- **Still wrong, different owner:**
  - `puts [incr a($k)]`, `set r [incr a($k)]`, `[append a($k) z]` and `[lappend a($k) y]` draw W211, and O126 deletes `set a(x) 1`. **This is a miscompile:** the opt rewrite prints 1 where tclsh prints 2. Cause: `ir_helpers::variable_write_effects_from_commands` treats the target as `InvocationWord::Dynamic`, which yields an opaque barrier with no read. A top-level `incr a($k)` is fine.
  - `upvar 0 a($k) e; puts $e` draws W211 through the same-frame alias, but opt keeps the store.
  - The existing W210 false positive on `[info exists a($k)]` for a never-set array remains. It now names `a` instead of `a(k)` (group 6).

## Tests (not run)
- `tcl-compiler/src/var_refs.rs` `tests::a_computed_key_name_role_read_reads_the_array`
- `tcl-cli/tests/value_transfers_cli.rs` `a_computed_key_or_whole_array_read_uses_every_element` checks 12 shapes:
  - no W211 on any of them;
  - opt keeps the store, and the rewrite behaves alike on 8.4–9.1;
  - the control `a(y)` still draws W211 at 1:17, and opt drops that store.

Expectations come from the base binary and tclsh 8.4–9.1; rustfmt passes.

## Not verified
Compile, clippy and the test suites. One possible side effect: slot-allocation liveness becomes more conservative for computed-key reads.
