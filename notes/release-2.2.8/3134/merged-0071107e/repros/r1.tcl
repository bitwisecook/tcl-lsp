namespace eval a {}
proc p {} {set a::b 3; return}
p
puts $a::b
