proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
proc twice {name} {upvar 1 $name w; bump w; bump w}
set g 1
proc c {} {bump ::g; return $::g}
puts [c]
puts $g
