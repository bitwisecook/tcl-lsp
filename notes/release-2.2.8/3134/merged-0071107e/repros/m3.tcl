namespace eval a {variable b 0}
proc p {} {set a::b 3; return [expr {$a::b + 1}]}
puts [p]
puts $a::b
