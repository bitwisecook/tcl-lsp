# Execution trace returns break on the second loop iteration

The trace on the builtin continuation invokes a helper that returns `TCL_BREAK` on the second iteration. The final missing read remains reachable. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 each pass the fixture's expected error control. Each fixture was run with a six-second shell timeout and exited normally.

The `76d6ef42` cutoff uses the resolved command identity. The registry's command-resolution impact excludes execution traces, so the identity proof alone is insufficient. The current scope decision is tracked on the coordination board under Q02.8.
