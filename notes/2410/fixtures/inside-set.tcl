proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
proc twice {name} {upvar 1 $name w; bump w; bump w}
set g 1
proc c {} {set r [bump ::g]; return $r}
c
puts $g
