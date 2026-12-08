proc p {} {return [expr {$undefined + 0 * 0}]}
proc q {} {set x [expr {$undef2 * 0}]; return 7}
puts [q]
