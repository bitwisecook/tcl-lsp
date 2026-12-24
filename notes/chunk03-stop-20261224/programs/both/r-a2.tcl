interp alias {} bump {} incr
proc p {x} {set a($x) 41; set y [bump a($x)]; puts $a($x)$y}
p 0
p 1
