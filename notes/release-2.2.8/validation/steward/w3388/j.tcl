proc p {} {set d [dict create alpha 1]; dict with d {incr alpha}; return $d}
puts [p]
