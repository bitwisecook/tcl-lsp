proc ::tcl::mathfunc::poke {x} {return $x}
proc f {} {set y 1; set z [expr {poke(1)}]; return $y}
puts [f]
