namespace eval a {}
proc p {} {set a:::b 3; puts $a:::b}
p
puts $a:::b
