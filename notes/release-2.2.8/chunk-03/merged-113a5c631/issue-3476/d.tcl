proc h {b} {uplevel 1 $b}
proc g {} {uplevel 1 {set k 5}}
proc p {} {set x 3; h {eval [list puts $x]}; h {set c {puts $x}; eval $c}; g; return $k}
proc q {} {set x 4; h {eval [list set x 9]}; puts $x; h {g}; return $k}
puts [p][q]
