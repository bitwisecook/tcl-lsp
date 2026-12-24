proc p {} {set n {set n 5}; eval $n; puts $n}
puts [catch p r]$r
