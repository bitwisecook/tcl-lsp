namespace eval a {}
proc p {} {set a::b 3; puts [namespace eval a {set b}]}
p
