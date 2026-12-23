proc p {} {set n 7; foreach {*}{n {1 2}} {puts $n}; puts $n}
puts [catch p r]$r
