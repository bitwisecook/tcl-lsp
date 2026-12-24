proc p {} {set n {a 1}; dict for {n v} $n {puts $n$v}; puts $n}
puts [catch p r]$r
