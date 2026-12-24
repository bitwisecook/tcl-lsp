proc setn {v} {upvar 1 $v y; set y 3}
proc p {x} {set n 1; if {$x} {setn m; puts $n$m}}
p 0
p 1
