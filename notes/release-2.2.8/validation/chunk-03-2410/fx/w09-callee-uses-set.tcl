proc setv {n} {upvar 1 $n v; set v 42}
proc c {} {setv ::g}
set g 1
c
puts $g
