proc p {c} {set x $c; if {$c} {if {[catch {set c 7}]} {puts no}; puts "x=$x"}}
p 1
p 0
p 3
