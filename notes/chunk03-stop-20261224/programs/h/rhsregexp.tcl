proc p {c} {set x $c; if {$c} {if {[regexp {(.)} q m c]} {puts "x=$x"}}}
p 1
p 0
p 3
