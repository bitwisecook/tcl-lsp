proc p {} {set n 3; set i n; incr $i $n; puts $n}
puts [catch p r]$r
