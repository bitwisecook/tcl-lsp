proc p {} {set n nofile; catch {gets $n n}; puts $n}
puts [catch p r]$r
