# C213 same-command substitutions and W210

GitHub and the tracker showed no active owner for the #2374 follow-up on 2026-12-13. The C213 worktree starts at rust `d3f6e2d34` on `codex/audit-c213-substitution-order`. The shared owner is the W210 read verdict (S13).

The [reference results](tcl-results.json) cover the original 14 witnesses and three scalar controls on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

- [s1](s1.tcl) and [s2](s2.tcl) print `1 1` on every release. The earlier `eval` and `uplevel 0` substitutions define the later scalar read in the same frame.
- [x4](x4.tcl) raises a missing array element on every release. The read of `a(j)` runs before the substitution that would set it.
- [x3](x3.tcl) raises on 8.4 only. On 8.5 and later `incr` initialises the missing cell and the script prints `1 1`.
- The [earlier scalar read](scalar-read-first.tcl), [other frame](different-frame.tcl) and [unrelated scalar](unrelated-scalar.tcl) controls raise a missing variable on all five releases.

Run the native fixture from this directory to preserve the file name in the error trace. Repeat the diagnostic probes from the issue worktree with a fresh build.

```sh
"$reference_tclsh" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```

## Fresh product re-check

A clean build of rust `d3f6e2d34` reproduced the report. CLI and settled LSP agree on W210 in all 85 product comparisons. [Fresh baseline and coordinates](fresh-baseline.tsv)

- The reported `eval` and `uplevel 0` cases warn at CLI 2:28 and 2:33 and settled LSP 1:27 and 1:32 on every profile. The scalar read after `unset` and the array element written again by `eval` also warn on every profile. All four programs succeed in the five Tcl releases.
- The earlier array read in [x4](x4.tcl) raises in all five Tcl releases and has no W210 in either product. The [8.4 increment control](x3.tcl) raises an absent-element error on that release and is also quiet.
- The remaining 59 case and profile pairs agree with Tcl. The three missing scalar controls retain W210. The direct same-command write and successful array cases stay quiet.

## Release disposition

Deferred pending existence facts at ordered reads within a command. The current read verdict uses the pre-statement existence fact and suppresses literal-element findings if that statement has a substitution. The existing substitution-write suppression also indexes effects by statement rather than by the position reached during substitution. The fix needs the existing word and script walk to retain the resolved frame and effects up to each read. The before-write and different-frame controls show why broadening the statement-level suppression would lose valid warnings. The same source-order requirement applies to the [C3 alias controls](../../2658/current-owner-contract.md).
