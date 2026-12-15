proc p {name} {probe::alias 1 known a $name b; set b 2}
proc c {} {set x 1; set known 0; p x; return $x}
puts [c]
