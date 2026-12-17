proc bad {n} {upvar 1 $n v; incr v; error boom}
proc c {} {catch {bad ::g}}
set g 1
c
puts $g
