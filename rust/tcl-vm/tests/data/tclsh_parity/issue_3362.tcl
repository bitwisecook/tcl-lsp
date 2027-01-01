# #3362: Miscompile: TclVM `break` in the step of a `for` ends the wrong loop
proc a {} {set r {}; for {set i 0} {$i<4} {incr i; if {$i==3} break} {lappend r $i}; list $r $i}
proc c {} {set r {}; foreach j {1 2} {for {set i 0} {$i<4} {incr i; if {$i==2} break} {lappend r $j$i}; lappend r x}; set r}
puts [catch a m]:$m
puts [catch c m]:$m
