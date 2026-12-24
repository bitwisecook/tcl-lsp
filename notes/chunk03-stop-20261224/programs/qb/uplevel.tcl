proc p {} {set n abc; uplevel 0 {regsub b $n X n}; puts $n}
puts [catch p r]$r
