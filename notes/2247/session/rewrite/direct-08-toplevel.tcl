set d {a 1 b 2}
::tcl::dict::with d {set c [expr {$a + $b}]}
puts $c
puts $d
