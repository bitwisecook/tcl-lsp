proc p {x} {set m 7; set n $m$x; if {$x} {set y [incr m]; puts $n$y}}
p 0
p 1
