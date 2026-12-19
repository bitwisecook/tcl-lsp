namespace eval a {variable b 0}
proc p {} {set a::b 3; puts $a::b; return}
p
puts $a::b
