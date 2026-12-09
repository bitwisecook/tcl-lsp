namespace eval ns {
  proc incr {args} {puts nsincr; return 0}
  proc user {} {set y 0; incr y; return $y}
}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
puts [c]
puts [ns::user]
