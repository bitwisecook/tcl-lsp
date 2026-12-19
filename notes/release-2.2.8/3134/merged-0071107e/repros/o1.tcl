namespace eval a {variable b 0}
proc peek {} {puts $a::b}
proc p {} {set a::b 1; peek; set a::b 2; return}
p
puts $a::b
