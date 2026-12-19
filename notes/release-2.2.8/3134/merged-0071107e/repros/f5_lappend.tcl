namespace eval a {variable b 0}
proc p {} {lappend a::b x; return}
p
puts [set a::b]
