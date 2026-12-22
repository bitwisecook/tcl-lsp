proc p {x} {set n 41; if {$x && ![string length [rename incr plus]] && [plus n]} {puts yes}; puts $n}
p 0
p 1
