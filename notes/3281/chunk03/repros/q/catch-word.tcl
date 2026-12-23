proc p {} {set n {set q 3}; catch $n n; puts $n}
puts [catch p r]$r
