proc p {x} {set n 41; if {$x} {set y [incr n]; puts $y} else {catch {if {[info exists n]} {puts e}}}}
p 0
p 1
