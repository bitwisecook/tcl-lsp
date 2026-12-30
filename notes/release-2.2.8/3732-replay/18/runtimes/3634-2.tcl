proc show args {puts $args}
proc p x {info exists x; array size a; namespace current; file tail a/b; clock seconds; binary format c 1; encoding names; dict size {a 1}; string cat a b}
trace add execution p enterstep show
catch {p abc}
