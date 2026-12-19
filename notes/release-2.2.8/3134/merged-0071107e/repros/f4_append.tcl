namespace eval a {variable b 0}
proc p {} {append a::b x; return}
p
puts [set a::b]
