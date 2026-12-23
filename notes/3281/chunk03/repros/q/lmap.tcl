proc p {} {set n {1 2}; foreach {n m} $n {puts $n$m}; puts $n}
puts [catch p r]$r
