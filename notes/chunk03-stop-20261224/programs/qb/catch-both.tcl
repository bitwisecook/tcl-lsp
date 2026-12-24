proc p {} {set n {error x}; catch $n n o; puts $n}
puts [catch p r]$r
