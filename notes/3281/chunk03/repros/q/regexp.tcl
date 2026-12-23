proc p {} {set n abc; regexp {b.} $n n; puts $n}
puts [catch p r]$r
