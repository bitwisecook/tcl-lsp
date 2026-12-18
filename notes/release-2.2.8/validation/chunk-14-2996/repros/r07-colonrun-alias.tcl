namespace eval a {}
proc p {} {set a:::b 3; set a::b 4; if 1 "puts \$a:::b"}
p
