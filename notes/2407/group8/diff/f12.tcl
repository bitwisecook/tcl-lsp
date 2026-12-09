proc a {} {set y 1; b y; return $y}
lappend ::auto_path .
proc unknown {args} {puts unknown:$args; return 0}
puts [catch a m]
proc b {name} {upvar 1 $name v; incr v 2}
puts [a]
