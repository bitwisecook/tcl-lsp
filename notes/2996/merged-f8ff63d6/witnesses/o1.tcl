namespace eval a {}
proc p {} {set a:::b 3; eval {puts $a:::b}}
p
