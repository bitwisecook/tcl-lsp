namespace eval a {variable b; array set b {}}
proc p {} {set a::b(k) 3; return}
p
puts [set a::b(k)]
