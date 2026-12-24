proc p {} {set n abc; eval {regsub b $n X n}; puts $n}
puts [catch p r]$r
