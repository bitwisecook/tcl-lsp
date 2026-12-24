proc p {} {set b {puts x}; set n {1 2}; foreach n $n $b; puts $n}
puts [catch p r]$r
