proc expr {args} {return 5}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
proc keep {name} {upvar 1 $name v; set v 1}
proc k {} {set z 0; keep z; return $z}
puts [c]
puts [k]
