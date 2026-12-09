proc twice {name} {upvar 1 $name w; bump w; bump w}
proc c {} {set x 0; twice x; return $x}
proc runner {} {puts [c]}
rename runner early
catch {early}
proc bump {name} {upvar 1 $name v; incr v}
early
