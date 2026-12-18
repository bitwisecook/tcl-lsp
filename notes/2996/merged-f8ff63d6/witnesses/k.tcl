namespace eval a {}
proc p {c} {set a:::b 1; if {$c} {puts $a:::b}; puts "v=\$a:::b"}
p 0
