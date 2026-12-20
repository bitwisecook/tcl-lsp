# Chunk 11 restart for #3013

Fresh TclVM and standalone builds at `fdeecbe762a4981629f829de5ce46744e757602c` were compared against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 by file and stdin. The regressions assemble the issue's qualified, self-upvar, trace-only listing, element alias and last scalar alias controls. Both runtimes have at least one mismatch on each of the ten release/entry pairs. [Raw baseline](baseline-replay.json)

- TclVM uses the 9.x qualified lookup path in the 8.x profiles, rejects existing self-upvar with the wrong error and silently accepts a missing self-target. It lists a trace-only namespace variable and keeps the undefined scalar after its final alias goes away.
- Standalone resolves the qualified controls and releases the final scalar alias as Tcl does. It accepts self-upvar, lists a trace-only namespace variable and retargets an element alias after the array is destroyed, including overwriting a new array at the same path.
- Both runtimes create a missing array for an element alias, as native Tcl does. #3026 supplied that part of the C190 behavior.

The fail-first shared fixture is committed at `ed2ac0c5e` on `codex/2.2.8-11-3013`.
