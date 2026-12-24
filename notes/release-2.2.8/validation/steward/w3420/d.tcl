proc p {} {set a 1; lassign {8 9} a b; return $a$b}
puts [p]
