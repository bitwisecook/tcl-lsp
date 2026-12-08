# #2426 group 4: W123 consumers parse the rendered message

Scope taken here: the reproduced W123 gap. The repository-wide envelope in the issue body stays open as tech debt.

Base `origin/rust` d7c1f7b7, fresh debug server. Workspace `ws/` (with `.tcl-lsp.ini` enabling
`[features] crossFileResolution = true`):

```tcl
# lib.tcl
proc it {} { return 1 }
proc {it's ok} {} { return 2 }
# main.tcl
it's
{it's ok}
neverDefinedAnywhereAtAll
```

```bash
python3 .claude/skills/tcl-probe/tcl_probe.py lsp diagnostics ws/main.tcl --settle --also-open ws/lib.tcl --require-fresh
```

Baseline settled publish: one W123, at line0 2 (`neverDefinedAnywhereAtAll`). The W123 for `it's` (line0 0) is
missing: `w123_command_name` takes the text between the first two apostrophes of `Unknown command 'it's'`, gets
`it`, and the project tier finds the workspace proc `it`. Default settings (no ini) keep both W123s.

Oracle (`oracle.tcl`, oracle.log): 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 all print
`1 invalid command name "it's"`, `0 2`, `1 invalid command name "neverDefinedAnywhereAtAll"`.

Parsers of the message found: `tcl_lsp_core::cross_file_calls::w123_command_name` (project tier, server package
and auto-load refinement, server tests), `tcl_lsp_db::w123_command` (cross-file resolution, per-symbol demand) and
`analyser::diagnostics::var_command::extract_quoted_word` (interpolated head folding).
