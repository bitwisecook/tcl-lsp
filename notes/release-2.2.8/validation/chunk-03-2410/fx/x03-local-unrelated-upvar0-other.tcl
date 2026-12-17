proc bump {n} {upvar 1 $n v; incr v}
proc c {} {upvar #0 other x; bump x}
set g 1
set other 3
c
puts $g,$other
