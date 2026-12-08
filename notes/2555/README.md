# #2555 — false W103 / T100 on `open [file join [file normalize …] name]`

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Branch `claude/group10-2555` from `origin/rust` 0f9271d8.

## Baseline (fresh debug build of rust 79857da2 + the #2382 folding change, which does not touch this path)

```
python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed exact.tcl
binary   target/debug/tcl  mtime 2026-12-08T21:26:56Z  fresh
exact.tcl  auto  7:12  6:11  warning  W313  file mkdir with normalised path ($targetdir) — verify it stays within the intended directory …
exact.tcl  auto  8:1   7:0   warning  T100  Tainted variable $targetdir flows into open; possible code injection
```

The reported W103 is already gone (`refine_w103_paths`). T100 reports the same impossible pipeline on line 8.
W313 on line 7 is expected (the issue accepts it).

## Oracle (`oracle.log`)

- `exact.tcl` runs and writes `grill/foo_bar.txt` (`foo bar`) on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.
- `tilde.tcl` with `HOME='|echo pwned'`: 8.4 `file normalize ~` → `|echo pwned` (pipe-capable);
  8.5/8.6 → `/cwd/|echo pwned`; 9.0/9.1 → `/cwd/~`. `file normalize ""` → `""` everywhere.
- `join.tcl`: `file join [file normalize ""] "|echo hi"` → `|echo hi` and `file join "|echo hi" out.txt` →
  `|echo hi/out.txt` on every release, so the base must be normalised and the later components literal.

## Cause and owner

W103's proof (`refine_w103_paths`, security.rs) was private to the analyser. The taint engine's T100 sink filter
for `open` (`emit_sink_warnings`, taint.rs) had no equivalent, and the lattice cannot express it: `file join`
clears `PATH_NORMALISED` (`shape_unproven`) and stamps only `PATH_JOINED`.
