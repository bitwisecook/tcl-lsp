# Break returned on the second loop iteration

Native Tcl reaches the missing read after the helper returns `TCL_BREAK` on every pinned release. Each shell passed the fixture's expected error control.

Compiler regression `bed8a8fd` expected one W210 and received zero. At `76d6ef42` the focused compiler group passed all 11 cases. The cutoff now requires an actual continuation completion and exactly one resolved zero-argument continuation in the body.
