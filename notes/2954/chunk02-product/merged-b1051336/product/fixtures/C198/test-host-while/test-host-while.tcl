proc p {k} { set a(x) 1; while {[string length $k]} {if {[info exists a($k)]} {puts yes}; break} }
puts [p x]
