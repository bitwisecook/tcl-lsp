proc p {} {set n abc; time {regsub b $n X n}; puts $n}
puts [catch p r]$r
