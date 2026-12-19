namespace eval a {variable b 0}
proc p {} {incr a::b; return}
p
puts [set a::b]
