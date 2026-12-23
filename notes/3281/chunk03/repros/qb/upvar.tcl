proc p {} {set n m; upvar 0 $n q; set q 2; puts $n$m}
puts [catch p r]$r
