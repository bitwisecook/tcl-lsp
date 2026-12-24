proc p {} {set a 1; set b 2; foreach {a b} [list $b $a] break; puts $a$b}
puts [catch p r]$r
