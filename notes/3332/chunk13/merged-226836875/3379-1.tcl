proc b {} {set r {}; lappend r x[if 1 {return -code break x}]y}
puts [catch b r]:$r
