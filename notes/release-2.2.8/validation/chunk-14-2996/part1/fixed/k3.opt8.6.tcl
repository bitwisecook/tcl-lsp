namespace eval a {}
proc p {c} {set a:::b 1; if {$c} {puts $a:::b}; if 1 "puts \$a:::b"}
p 0
