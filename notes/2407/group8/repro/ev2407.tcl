proc twice {name} {upvar 1 $name w; bump w; bump w}
proc c {} {set x 0; twice x; return $x}
after 0 {set ::early [catch c]}
update
proc bump {name} {upvar 1 $name v; incr v}
puts "$::early [c]"
