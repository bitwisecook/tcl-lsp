# #2635 group 4: extract variable overwrites an existing `result`

Base: `origin/rust` d7c1f7b7, debug build in /home/user/tcl-lsp (`cargo build -p tcl-cli -p tcl-lsp-server`).

## Reproduction (fresh LSP, 0-based)

```bash
python3 .claude/skills/tcl-probe/tcl_probe.py lsp code-action repro.tcl --at '[string length abc]' --select \
    --apply 'Extract into variable' --language-id tcl8.6 --require-fresh --json > base-lsp.json
```

Request range0 1:5–1:24. Binary `target/debug/tcl-lsp-server` mtime 2026-12-08T17:39:09Z, fresh. Action
`Extract into variable '$result'`, status APPLIED. Transformed source:

```tcl
set result old
set result [string length abc]
puts $result
puts $result
```

`cmp.sh repro.tcl base-transformed.tcl` (stdout, stderr and exit compared per release): see base-cmp.txt.
All five pinned releases (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0) print `3`/`old` for the original and `3`/`3`
after the edit.
