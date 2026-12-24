proc p {} {set n abc; regexp {z} $n n; puts $n}
puts [catch p r]$r
