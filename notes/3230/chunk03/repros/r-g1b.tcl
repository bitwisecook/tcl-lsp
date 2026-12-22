proc p {x} {catch {set n 41; if {[incr n]} {puts $n}}}
p 0
p 1
