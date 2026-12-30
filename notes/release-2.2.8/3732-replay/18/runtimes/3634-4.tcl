proc show args {puts $args}
proc p x {info exists x; array size a; namespace current; file tail a/b; binary format c 1; encoding names; string range abc 0 1}
trace add execution p enterstep show
p abc
