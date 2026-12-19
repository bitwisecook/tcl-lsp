namespace eval a {variable b 0}
proc p {} {set x 1; set a::b $x; set x 2; return}
p
puts [set a::b]
