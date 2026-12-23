proc p {} {set n {error x}; catch $n m n; puts $m}
puts [catch p r]$r
