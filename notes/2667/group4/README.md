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
