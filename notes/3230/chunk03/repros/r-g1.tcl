rename incr plus
proc p {x} {catch {set n 41; if {[plus n]} {puts $n}}}
p 0
p 1
