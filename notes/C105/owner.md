# Direct frame filename after an info script override

The plain fixture checks the physical script path through both `info frame 0` and `info script` before and after a setter. Execute it as the main script and again by feeding `source plain.tcl` into stdin in the fixture directory.

All pinned Tcl releases with `info frame` display the replacement filename in the main file's frame, while standalone retains the physical one. The sourced case can depend on actual evaluation mode. The small sourced fixture shows the same discrepancy on 8.5 and 8.6 and agrees on 9.0 and 9.1. A longer compiled source keeps physical provenance. Keep this display selection inside the frame owner and preserve the original filename for errors and recorded method bodies.
