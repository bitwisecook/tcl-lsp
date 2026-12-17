proc helper {n} {global g; incr g 10}
proc c {} {helper ::g}
set g 1
c
puts $g
