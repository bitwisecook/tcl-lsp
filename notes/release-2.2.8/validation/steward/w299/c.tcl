proc p {} {set dead 1; set x 2; return $x}
proc q {} {set x 1; set x 2; return $x}
proc r {} {set dead 1; return [eval {set live 2}]}
puts [p][q][r]
