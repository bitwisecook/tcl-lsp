proc p {x} {set n 41; if {$x} {catch {if {[info exists n]} {puts e}}; set y [incr n]; puts $y}}
p 0
p 1
