proc bump0 {n} {upvar #0 $n v; incr v}
proc c {} {bump0 g}
set g 1
c
puts $g
