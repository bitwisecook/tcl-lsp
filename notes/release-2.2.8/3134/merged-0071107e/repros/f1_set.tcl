namespace eval a {variable b 0}
proc p {} {set a::b 3; return}
p
puts [set a::b]
