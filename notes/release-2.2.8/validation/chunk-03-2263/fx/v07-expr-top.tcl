set x 5
set y [expr {[string length [unset x]] + 1}]
puts $y
puts $x
