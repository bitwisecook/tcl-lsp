proc p {c} {set x $c; if {$c} {if {[incr c] > 1} {puts "x=$x"}}}
p 1
p 0
p 3
