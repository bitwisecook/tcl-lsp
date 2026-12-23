proc p {} {set n a,b; foreach n [split $n ,] {puts $n}; puts $n}
puts [catch p r]$r
