namespace eval a {}
proc p {} {set a::b 3; if 1 "puts \$::a::b"}
p
