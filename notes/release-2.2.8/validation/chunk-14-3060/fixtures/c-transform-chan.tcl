package require tcl::transform::core
oo::class create T {
    superclass ::tcl::transform::core
    method read {ch d} { return $d }
    method write {ch d} { return $d }
    method finalize {ch} { next $ch }
}
set f [file tempfile p]
close $f
set ch [open $p w]
chan push $ch [T new]
puts $ch hi
close $ch
file delete $p
