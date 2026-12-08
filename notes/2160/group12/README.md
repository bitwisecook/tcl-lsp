# #2160 — group 12

Owner: group 12 agent (session_017u5g3JiNiy722UM1euC4mk). Branch
`claude/great-wozniak-qjg1pn-2160`, off `origin/rust` `ad097fb368`.

## What was still wrong on `ad097fb368`

`::scf::_extract_blocks` no longer spins on current `rust` (`blocks 2`), but the
VM still diverged in three ways. All three come from the codegen for an
inlined ("complex") `foreach` in
`rust/tcl-compiler/src/codegen/emitter/generate.rs`:

1. **The inner loop never ran.** The emitter suppressed every `Goto` from a
   complex-foreach body block to *any* complex-foreach header, treating it as
   the body's own back edge. A switch arm inside an outer `foreach` that enters
   an inner `foreach` jumps to the *inner* header. That jump was dropped, so
   `FOREACH_START` never ran and the inner loop was skipped.
   `::scf::_parse_properties` lost a nested `source-address-translation` block:
   `virtual_server_info` gave `snat_type {} snatpool {}`, where C gives
   `snat /Common/sp_out`.
2. **A `break` after a loop reused that loop's labels.** The emitter kept the
   last loop context when it laid out a block outside every loop. A `break`
   placed after an inner loop jumped back into that loop's exit path, so it ran
   again (`runaway` in `break-after.tcl`). `controls.tcl` and `after-loop.tcl`
   timed out (exit 124).
3. A proc-level `break`/`continue` after a loop completed silently, where C
   raises `invoked "break" outside of a loop` (`after-loop.tcl` a3/a4).

## Fix

- `complex_body_blocks: HashSet` becomes `complex_body_owners: HashMap` (body
  block → owning header). The back edge is suppressed only when the target is
  the block's own header.
- A block outside every loop clears `continue_target` and `break_target`.

`fix-final.patch` is the exact emitter diff.

## Test first

Three tests in `rust/tcl-vm-cli/tests/top_level_e2e.rs`, each on 8.4, 8.5,
8.6, 9.0 and 9.1 with C's stdout, stderr and exit status:

- `nested_foreach_enters_complex_inner_loop`
- `scf_loader_keeps_nested_source_address_translation`, which sources the real
  `rust/tcl-irule-test/tcl/scf_loader.tcl`
- `break_after_an_inner_loop_leaves_the_enclosing_loop`, whose guard turns a
  re-run `break` into `exit 1` instead of a hang

With the emitter change reverted (`git apply -R fix-final.patch`), all three
fail (`test-red.log`):

```
cargo test -p tcl-vm-cli --test top_level_e2e -- --exact <test>
nested_foreach...:  left: ("entered {type snat pool /Common/sp_out}\n{} {}\n", "", 0)
scf_loader...:      left: ("blocks 2\nmembers {...}\nfields {} {}\n", "", 0)
break_after...:     left: ("runaway\n", "", 1)
```

With the fix: `test result: ok. 15 passed; 0 failed` (`test-green.log`).

## Release matrix

Command, from this directory, `TCL_LSP` pointing at a product checkout:

```
LANG=C.UTF-8 TIMEOUT=20 diffrel.sh <tclvm> <script>.tcl <outdir>
```

The binaries are listed in `binaries.sha256`: `tclvm-red` is the build with the
fix reverted, `tclvm-fixed` the branch head. Oracles are the pinned 8.4.20,
8.5.19, 8.6.18, 9.0.5 and 9.1.0.

| script | before (`before/status.tsv`) | after (`after/status.tsv`) |
|---|---|---|
| nested-foreach | 8.5–9.1 stdout DIFF | all same |
| scf-load | 8.5–9.1 stdout DIFF | all same |
| break-after | all `runaway`, exit 1 | all same |
| controls | 8.6–9.1 timeout (124); 8.4/8.5 stdout+stderr DIFF | stdout same; 8.4/8.5 errorInfo line DIFF (pre-existing, C163) |
| after-loop | all timeout (124) | 8.5–9.1 same; 8.4 a5 DIFF (C54) |
| catch-codes, caught-in-loop, inline-loop | DIFF | DIFF, unchanged: C54 (`[break]` / `[continue]` inside a word) |

8.4 already matched on nested-foreach and scf-load before the fix. The VM does
not inline those loops for 8.4.

## Left open, recorded separately

- **C54**: `break`/`continue` inside a command substitution (`set x [break]`,
  `list [continue]`) completes with `0` on the VM, where C returns 3/4 from the
  word. That is a different mechanism (word-substitution completion codes), so
  it stays out of this PR.
- **C163**: on 8.4/8.5 the errorInfo `(procedure "t4" line N)` frame is wrong
  for an error inside a `foreach` body that also holds an inlined loop and an
  `if … continue`. In `einfo4.tcl` C reports line 5 (the failing `lmap`), the
  VM line 3 (the enclosing `foreach`) on both 8.4 and 8.5; in `controls.tcl`
  the VM reports line 3 on 8.4 and line 1 on 8.5. `einfo5.tcl`, with only the
  `lmap` in the `foreach` body, matches; 8.6 matches both (`einfo/status.tsv`). Same before and
  after this fix.
