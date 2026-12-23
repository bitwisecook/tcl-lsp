proc p {} {set n {1 2}; foreach n $n {*}{{puts $n}}; puts $n}
puts [catch p r]$r
