proc p {} {set d {a 1}; set n d; dict with d {set a 2}; puts $d}
puts [catch p r]$r
