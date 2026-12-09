# #2667 group 4: Tcl 8.4 low-byte variable names in compact minify

Base `origin/rust` d7c1f7b7, fresh debug `tcl` (target/debug/tcl, 2026-12-08T17:39Z). For each file and release:

```bash
tcl minify --compact --dialect tcl$v FILE > m.tcl
cmp.sh FILE m.tcl $v   # stdout, stderr and exit, LC_ALL=C.utf8, pinned tclsh
```

| file | 8.4.20 | 8.5.19, 8.6.18, 9.0.5, 9.1.0 |
| --- | --- | --- |
| orig.tcl `set م prefix; puts $متغير` | MISMATCH: original `prefixتغير`, minified `can't read "م"` | MATCH `$متغير` |
| str.tcl `puts "$متغير"` | MISMATCH: same error | MATCH |
| ex.tcl `catch {expr {$م*3}}` | MISMATCH: original `0/6`, minified `1/syntax error ... "$ م*3"` | MISMATCH: caught message `"$ م*3"` vs `"$م*3"` (C135) |

Minified output on every profile: `proc p {} {set b local;set a prefix;puts $متغير};p` (orig) and
`... expr {$ م*3} ...` (ex). `tcl format --dialect tcl8.4 orig.tcl` matches on all five releases.

## Red first (2026-12-08)

Test files from claude/group4-2667 applied to the baseline checkout (/home/user/tcl-lsp at d7c1f7b7), reverted after:

    cargo test -p tcl-lsp-core --test minify_residual tcl84   # 2 failed
    cargo test -p tcl-cli --test cli compact_minify_keeps_tcl84 # failed: tcl8.4 `expr {$ م*3}` -> syntax error vs 0/6

(red-core.log, red-cli.log)

## Fix (claude/group4-2667)

Fresh `target/debug/tcl` (02:16Z, newer than every source edit). Same loop: all 15 file × release runs MATCH (fixed-cmp.log). 8.4 minify now writes `${a}تغير` and `expr {$a*3}`; 8.5+ keep `$متغير` and `expr {$م*3}` byte-for-byte (C135). `format --dialect tcl8.4` MATCH on all five.

Fresh LSP (tcl-lsp-server 02:34Z, --require-fresh, --server-dir .), references at `--at 'م prefix'` (0-based 0:32):
- tcl8.4: 2 locations, decl 0:32–0:33 `م`, use 0:47–0:49 `$م`
- tcl8.6: 1 location (decl only); `$متغير` is literal text

Suites (gates.log): core-types, lexer, dialect, test-support, lsp-core, cli, runtime parser_gaps pass. The one failure, tcl-spectcl `cache::tests::evaluated_rows_replay_templated_packs_and_respect_trust`, is pre-existing: it passes alone 3/3, fails on clean rust, and is fixed by PR #2835 (C139). rust-check: registry-axes line drift regenerated, then rc=0. prep-pr rc=0.
