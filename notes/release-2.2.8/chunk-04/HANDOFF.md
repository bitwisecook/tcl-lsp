# Chunk 04 handoff, 2026-12-24 (stopped by the maintainer's order)

`rust` was `b1337f041`. Every branch below is pushed. Nothing is running or scheduled.

## Open work

| Work | Branch, head | State |
|---|---|---|
| Closeout, [PR #3440](https://github.com/bitwisecook/tcl-lsp/pull/3440): #3354, #3356, #3361, C109 to C114 (#2990), C53 (#3003), C208 (#3014), tests for #3357 and #3367 | `claude/2.2.8-04-closeout`, `cf15ba088` | Ready for review, batch 3. Contains `rust` `b1337f041` and the `etherparse` commit of #3402. Codex clean on this head, no threads. CI was queued or running at the stop, no failure. |
| #3444 (unmarked) | `claude/2.2.8-04-3444`, `e3dd254af` | No PR. The fix works; `rust-check` fails on two clippy errors (below). |

`claude/2.2.8-04-3301`, `-3382` and `-3308` are merged. `claude/2.2.8-04-3301-wip` (`0c0326944`) only holds a local trial merge of `rust` into #3360; it has no work in it and can be deleted.

## Gates on #3440

- `7bc5a39e7`: `rust-check`; `tcl-compiler` 10,870 tests; 107 program runs.
- `72fdbc4d9` (one `match` moved since): `tcl-registry`; `cli`, `miscompile_cli_opt`, `miscompile_cli_structure`; all case files on 8.4, 8.6 and 9.0.
- `d2b25cc5e` (before the last merge of `rust`): `prep-pr`.
- `cf15ba088` (adds lockfile changes only): `rust-check`; `tcl-bigip` 224 tests; `cargo metadata --locked` for all eight lockfiles.

## Next steps

1. #3440: when CI is green on `cf15ba088` and the review is clean, and merging is allowed again, merge it. If `rust` has changed `cfg_builder/mod.rs`, `cfg_lower.rs`, `ir_helpers.rs` or `lowering/mod.rs`, merge `rust` locally first and run the shorter gates; push only if git conflicts or a gate fails.
2. Replay a clean build of the merge with `diff.py` and `closeout/*.tcl` (`g3356`, `garr`, `gfl` and `grev9` need 9.0 or 9.1) and `../gn.tcl`. Then comment on and close #3354, #3356 and #3361, and set their rows in `findings.json`.
3. Audit issues, after that merge:
   - #3003: C53 is fixed by #3440. C153 and C162: `g3003` (53 programs) and `g3003b` (4) had no wrong result on 8.4, 8.6, 9.0 and 9.1 at `3dcd25f30`. `tclvm` was compared with tclsh on 2026-12-23 on all five releases with the same programs (`early/vm3003.sh`, `early/c3003-*.tcl`, `early/vm162.tcl`): the octal counts of C153 and C162 are right, and the one difference, `lrepeat 0` on 8.5, is #3366.
   - #3014: C208 has 15 programs right on four releases. C160 (the `tclvm` message for `binary encode`) goes to chunk 13, after 2.2.8 (maintainer, 2026-12-24).
   - #2990: C109 to C113 no longer reproduce, C114 is fixed by #3440. P64 is linear: 100, 200, 400, 800 and 1,600 declined folds in one word take 1.9, 2.2, 2.8, 4.0 and 6.2 s in a debug build.
4. #3444: in `lowering/structured.rs`, clippy wants `let pairs: Vec<SwitchPair>;` in `lower_switch` (its first value is never read) and `as_chunks::<2>().0.iter()` for `chunks_exact(2)` in `listed_switch_pairs`. Then rerun `rust-check` and the full `tcl-cli` and `tcl-lsp-core` suites, which were not finished. Passed on `e3dd254af`: `prep-pr`, `tcl-compiler` 10,870 tests, 208 program runs (`g3444`, `gsw2`, `../g8`, `../g9` on four releases). Then a draft PR.

## Programs that differ and belong to others

`gr` r6, r6b: #3340. `gr` r8name: #3341. `g25` d8: #3386. `t9` a5: #3385. In `review/closeout`: `c` n24, `g` g28, g33, g36, g37 and `i` k6: #3383.

## Files

- `*.tcl`: replayed for the merged PRs (see `README.md`). `closeout/`: for #3440 and #3444. `early/`: first programs for the issues, and the `tclvm` check. `review/`: (`a` for #3360, `c1` and `c2` for #3410, `closeout` for #3440) programs and generators of the independent reviews; the generators have paths of the old machine in them.
