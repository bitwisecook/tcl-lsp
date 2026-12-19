namespace eval a {variable b 0}
proc p {} {set a::b 1; set a::b 2; return}
p
puts $a::b
