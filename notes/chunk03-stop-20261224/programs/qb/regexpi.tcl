proc p {} {set n abc; regexp -indices {b} $n n; puts $n}
puts [catch p r]$r
