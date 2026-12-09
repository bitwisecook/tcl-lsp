proc a {} {set y 1; b y; return $y}
after idle {puts idle:[a]}
proc b {name} {upvar 1 $name v; set v 3}
set done 0
after 10 {set done 1}
vwait done
puts [a]
