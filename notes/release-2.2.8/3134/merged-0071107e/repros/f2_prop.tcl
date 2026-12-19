namespace eval a {variable b 0}
proc p {} {set a::b 3; return $a::b}
p
puts [set a::b]
