# #2303 — group 13 evidence

Base: origin/rust 0f9271d8. Branch `claude/group13-2303`.

## Reproduction (product surface, pre-fix binary built from 79857da2)

Project made by the real installer, not by hand:

```bash
export XDG_CACHE_HOME=$W/cache
tcl pkg init --name demo --version 1.0.0
tcl pkg add dep 1.0.0 --source $W/dep-src     # dep ships dep.tclspec via `spec {packs {dep.tclspec}}`
tcl pkg install                                # lib/dep-1.0.0 -> $XDG_CACHE_HOME/tcl-lsp/tclpkg/cas/sha256/…/tree
printf 'dep::hi\ndep::hi extra\n' > main.tcl
```

- `before-cli-symlink.txt`: `tcl diag` on main.tcl with the installed link: no diagnostics.
- `before-cli-copy.txt`: control, the same tree copied into `lib/dep-1.0.0`: E003 at 2:9
  ("Too many arguments for 'dep::hi': expected at most 0, got 1").

Files: `main.tcl`, `tclpkg.tcl`, `tclpkg.lock`, `dep-src/`.

## Archived draft review

`patches/2303/{candidate,test-first}.patch`, `worktrees/tcl-agent-2303.patch`: base 559c1d2a,
never run under Cargo. Scope: adds `DirEntry::is_symlink` (tcl-lsp-core) and follows links in a
`lib` beside `tclpkg.lock` with a canonical-identity visited set. Kept: the identity set (cycles,
two links to one package, a link target also reachable directly) and the install-dir rule.
Changed: no new `DirEntry` field (an entry that is neither dir nor file is asked
`SourceStore::canonicalize` + `is_dir` only inside an install dir), and a followed package is
spelled canonical(`lib`)/link-name — the spelling a copied install already has — so a link and a
copy discover the identical set even when the workspace folder is reached through a link.
