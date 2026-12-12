proc ::tcl::mathfunc::poke {x} {uplevel 1 {set y 99}; return $x}
proc f {} {set y 1; set z [expr {0 && poke(1)}]; return $y}
puts [f]
