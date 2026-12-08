# #2542 before/after `tcl dis` (2026-12-08)

Corpus: the 72 `rust/tcl-compiler/tests/fixtures/codegen/matching/*.tcl` snippets,
`rust/tcl-cli/tests/fixtures/operand_width/bodies.tcl` and 10 scratch repros
(83 files) x `--dialect tcl8.4 tcl8.5 tcl8.6 tcl9.0 tcl9.1`.

- before: `tcl` built from origin/rust d7c1f7b7 (`/home/user/base/target/debug/tcl`)
- after: `tcl` built from the #2542 working tree

```
for v in 8.4 8.5 8.6 9.0 9.1; do ... cmp dis-base/$f dis-new/$f ...; done
8.4 files=83 differ=0
8.5 files=83 differ=1
8.6 files=83 differ=0
9.0 files=83 differ=0
9.1 files=83 differ=82
```

- 8.5 `run2542`: only `# foreach_continue_N:` / `# foreach_break_N:` label
  comments differ; instructions identical (`diff <(grep -v '^  # ' ...)` empty).
  The *before* binary itself prints different label numbers on two runs of the
  same file (md5 cf52f196... then 8c2075b3...), so this is pre-existing
  nondeterminism in label naming, not this change. Recorded as a separate
  finding.
- 9.1: with pcs, jump offsets, `1`/`4` width suffixes and `nop`s normalised
  away, the remaining differences in 8 files are exactly the intended renames:
  `incrScalar1Imm` -> `incrScalarImm`, `incrArray1Imm` -> `incrArrayImm`,
  `lreplace 3 2` -> `lreplace 3 singleIdx`. `empty.tcl` (no instructions
  but `done`) is identical.
