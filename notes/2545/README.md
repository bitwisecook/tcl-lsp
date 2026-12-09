# #2545 — corpus capture fix and recount (group 3, 2026-12-08)

Branch `claude/beautiful-fermat-1r7ndj-2545` (worktree /home/user/wt2545), from origin/rust f4335bdd.

## Draft reviewed

`work` commit 945d9446c ("Capture tclsh's procedure bodies as the parent
interpreter compiles them"). Base: `work` (10452 commits ahead of rust,
different architecture), but the change touches only
`scripts/capture/disasm.tcl` and `scripts/capture/bytecode.sh`, which are the
same on rust; `git apply --check` of its patch (capture-fix.patch) on rust is
clean. Its test status on `work` was the recount alone (no test target).

## Red

`scripts/capture/disasm.tcl` on rust evaluates each snippet in
`interp create -safe`. Tcl 9.0/9.1 safe interpreters have no
`tcl::unsupported::disassemble`, so every procedure body silently vanishes:

```
tclsh$v scripts/capture/disasm.tcl rust/tcl-compiler/tests/fixtures/codegen/matching
8.6 ByteCode headers: 112   (72 scripts + 40 procs)
9.0 ByteCode headers: 72    (procs missing)
9.1 ByteCode headers: 72    (procs missing)
```

And a child interpreter compiles bodies without the 8.6+ compact pass
(`Tcl_GetParent(interp) == NULL` gate in tclCompile.c), so even 8.6's bodies
keep markers no real proc in the main interpreter has.

## Green

After the patch, `./scripts/capture/bytecode.sh` (plus the 9.1 loop): 113
ByteCode bodies for each of 8.5, 8.6, 9.0, 9.1 (72 scripts + 41 procs).

## Recount (`recount.py`, exact instruction match per snippet, 72 snippets)

ours = `tcl dis --dialect tcl<v>`; "base" = origin/rust d7c1f7b7, "new" = with
#2542 (9.1 widths).

| refs \ ours            | 8.5 | 8.6 | 9.0 | 9.1 |
|---|---:|---:|---:|---:|
| old capture, base      | 19 | 55 | 21 | 0 |
| new capture, base      | 20 | 48 | 49 | 0 |
| new capture, #2542     | 20 | 48 | 49 | 48 |

- 9.0: 21 -> 49. The 28 were comparison artefacts (missing proc bodies).
- 8.6: 55 -> 48. Real divergences the child interpreter hid: tclsh's main
  interpreter compacts invoke-free bodies (no `startCommand`), ours does not
  (finding C131).
- 9.1: 0 -> 48 needs #2542.

## 2026-12-09: PR #2875 (head 5f3e8967)

Stacked on #2814. Gates, each with `source scripts/dev/agent-build-env.sh` and `LANG=C.UTF-8`, one at a time:

- `cargo test -p tcl-dialect --no-fail-fast`, `-p tcl-bytecode`, `-p tcl-compiler` (70 binaries), `-p tcl-vm` (70), `-p tcl-cli`, `-p tcl-explorer`: all ok.
- `make rust-check`: rc 0 after lowering the `bytecoded.rs` ratchets (value-transfers 4 to 2, registry-axes 13 to 12).
- `make prep-pr`: rc 0.
- `cargo test -p tcl-compiler --test codegen_tclsh_parity`: ok. Pins: 8.5 44, 8.6 5, 9.0 4, 9.1 4 of 72.

Array ensemble checked with `tcl::unsupported::disassemble` on 8.6.18, 9.0.5, 9.1.0: top-level `array set`, `array for`, `array na`, `array n`, `array $s`, `array size a b c`, `array names $arr` match. Inside a procedure, `array set`/`array unset` are still invoked where tclsh compiles them inline (pinned).

Findings: C184 (VM lacks six `::tcl::array::*` implementations), C185 (VM resolves the ambiguous `array n`).
