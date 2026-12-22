proc p {x} {set n 1; if {$x} {puts $n}; if {[regexp {(a)} $x -> n]} {puts k}}
p 0
p 1
