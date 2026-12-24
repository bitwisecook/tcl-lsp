rename incr plus
proc p {x} {set m 7; set n $m$x; if {$x} {set y [plus m]; puts $n$y}}
p 0
p 1
