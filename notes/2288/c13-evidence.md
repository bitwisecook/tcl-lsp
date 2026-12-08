# C13 / #2288 — group 1 evidence

Product branch: `claude/sleepy-carson-szmspg` from `origin/rust` d7c1f7b7.

## Oracles

C Tcl (manifest-pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0): [eval-plus.tcl](eval-plus.tcl) →
[eval-plus.oracle.txt](eval-plus.oracle.txt). `eval +[build]` substitutes the built script again on every release
(`can't read "secret": no such variable`); the `eval [build]` control returns 1.

```
for v in 8.4 8.5 8.6 9.0 9.1; do ~/.local/bin/tclsh$v eval-plus.tcl; done
```

Tk 8.6.18 and 9.0.5 built from `tmp/tk*/unix` against the pinned Tcl trees, run under `xvfb-run`:
[tk-bind-plus.tcl](tk-bind-plus.tcl) → [tk-bind-plus.oracle.txt](tk-bind-plus.oracle.txt).

```
xvfb-run -a env LD_LIBRARY_PATH=$d/tcl$v/unix:$d/tk$v/unix TCL_LIBRARY=$d/tcl$v/library \
    TK_LIBRARY=$d/tk$v/library $d/tk$v/unix/wish tk-bind-plus.tcl
```

- `bind`, `canvas bind` and `text tag bind` append a `+script` (both handlers run for `bind`).
- `ttk::treeview tag bind` stores `+two` literally and replaces: it must **not** declare the append syntax.
- `eval +[build]` inside wish: `invalid command name "+lappend"`.

## Before the fix (fresh binaries, d7c1f7b7)

`python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed …` → [cli-before.txt](cli-before.txt):
W101 only, no W105 for `eval +[build]` in tcl8.6 and tcl9.0; the historical bind source is clean.

`tcl_probe.py cases notes/2288/c13-cases.toml --require-fresh` → [cases-before.txt](cases-before.txt):
17 passed, 6 failed — the six failures are exactly `eval +[build]` missing W105 (CLI on 8.4–9.1, settled LSP).
Controls pass: `eval [build]` clean, quoted `"+[build] $x"` and composite `+$x[build]` draw W105, Tk bind `+[list …]`
clean, interpolated bind script draws W105.

Regression tests written first and watched fail:

```
cargo test -p tcl-compiler --lib plus_prefix_is_ordinary   # FAILED (no W105)
cargo test -p tcl-lsp-server --test e2e -- eval_plus_command_body tk_additive_bindings
#   eval_plus_command_body_fires_w105 FAILED, tk_additive_bindings_stay_silent ok
```

## Fix shape

- `tcl-registry`: `CommandSpec::plus_append_args` / `SubCommand::plus_append_args` (`&[u8]`), queried by
  `CommandRegistry::plus_appends_script` and `DocumentCommandSurface::plus_appends_script` (a document stub
  declares no such position). Declared on `bind` `[2]`, `canvas bind` `[2]`, `text tag` `[3]`; treeview left
  undeclared with the oracle cited. Sweep: every declared index must be a Body position.
- Analyser W105: the leading-`+` exemption now also requires the registry fact; consulted only after the body
  word starts with `+` and decomposes to one command substitution, so ordinary bodies pay no lookup or allocation.
- SpecTcl: `arg N -plus-appends` (vocabulary 2.3), studio schema/draft/renderer, reference docs.

## After the fix

(pending)
