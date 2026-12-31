# Replay of #3574 on merged `rust` 00349056b5 (#3748), chunk 05

2026-12-31. `tcl` was built from a clean checkout of the merge (`ci` profile). Compared with v2.2.7 (`227`) and `rust` f3239f129f (`merged`), the merge of #3727. Reference: tclsh 8.6.

**Result: fixed.** Both warnings of the issue are back, and a read after the script stays silent.

| Set | Programs | Result |
|---|---|---|
| Issue text: `catch {unset f}`, `unset -nocomplain f`, `[if {$t} $body]`, the read after the script | 4 | as expected, at the positions the issue gives |
| `issue-forms.py`: 4 loops (one of them none), 2 `unset` forms, 4 script forms, read before or after | 64 | read before: W210 in all 24 without `eval`, and W213 with each `catch {unset f}`. Read after: no W210 (v2.2.7: 24 false) |
| `unset-and-script.py` (chunk 04) | 600 | the 120 warnings that the first repair on the branch (c8177fe965) lost are there; none of its programs with the `unset` after the script warns |
| `caught-first-pass.py` | 1,260 | 270 right warnings, 0 false (v2.2.7: 240 right, 360 false) |
| Tcllib 2.0 `modules/exif/exif.tcl` line 440 | 1 | W213 is back |

## Left, not part of #3574

- `[eval $body]` in place of the `switch` is silent, as the issue says, and in v2.2.7 too.
- 30 of the 600 programs warn in f3239f129f and not here: `if {$i == 2} {script}; unset f` in a loop, and `if {$n} {catch {unset f}}` before the script. `w210-read-verdict.md` names both as a known limit.
- `puts $f; set rc [catch {eval $b} m]` in a procedure is silent, and v2.2.7 warns (48 of the 1,260 programs). It has been so since before f3239f129f, and chunk 02 has it.
