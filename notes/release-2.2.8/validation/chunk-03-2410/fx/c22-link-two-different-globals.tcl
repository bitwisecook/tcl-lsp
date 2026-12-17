proc bump {n} {upvar 1 $n v; incr v}
proc c {} {bump ::g; bump ::h}
set g 1
set h 10
c
puts $g,$h
