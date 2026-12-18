# C2 (T100 repeats #2555): replay on clean `rust` `f8ff63d6`

The fix is PR #2812, merged at `e7d47eee` on 2026-12-09. This replay uses a clean debug build of `f8ff63d6`, with `tcl_probe.py --require-fresh` for both the CLI and settled LSP.

- `exact.tcl`, the reporter's script:
  - Auto mode reports only W313 at 7:12, in both the CLI and settled LSP. There is no T100 and no W103.
  - With `--dialect` set to tcl8.5, 8.6, 9.0 or 9.1, it reports W313 only.
  - With tcl8.4 it reports T100 and W103. That is correct: on 8.4, `file normalize ~` returns `$HOME` unchanged, so it can start with `|` (see `../oracle.log`).
- `tcl84.tcl` (`# tcl-dialect: tcl8.4`): T100 at 3:1 and W103 at 3:13 remain in both the CLI and LSP. This matches the merged evidence.

Verified complete.
