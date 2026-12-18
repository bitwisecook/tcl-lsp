# Validation: #3061 (#2992 C242), merged as e77f5a89, compared with base 5f2833b8

Validator: Opus. The steward hand-verified the finding with the CLI against tclsh 8.6 and 9.0.

**Verdict: PARTIAL.** The PR's e2e passes 13/13 on the merged build. One P2 regression is filed as #3188 (C347). Nothing else regressed.

## Confirmed finding (C347, #3188)
The load-time ensemble-map evidence treats certain scripts as having run at load time:
- deferred scripts in `after`, `fileevent` and `time … 0`;
- `foreach` bodies, for `-subcommands`/`-parameters` clears.

Tcl does not run them at load time, so W001 is suppressed on calls that Tcl rejects. The repros are in #3188. In both, base gives W001, merged gives none, and tclsh errors.

## Checked and clean
- **Execution contexts:** top level, `[…]` in a quoted word, `{*}[…]`, `namespace eval`/`inscope`, `eval` and `uplevel #0` are accepted. Unexecuted or uncertain contexts keep W001.
- **`expr` short-circuit:** 17 shapes checked.
- **Built-in ensembles:** `string`, `info`, `chan`, `array`, `binary`, `clock`, `file`, `encoding`, `namespace` and `zlib` on 8.5, 8.6 and 9.0.
- **Ordinary code:** hover, definition and W001 are identical.
- **Robustness and speed:** no panics; timings equal base.
- **Conservative limits, equal to base:** a second `dict replace` addition, and abbreviated added keys.
- **`runtime/rust` parity:** no test vectors were added, so nothing to check.
