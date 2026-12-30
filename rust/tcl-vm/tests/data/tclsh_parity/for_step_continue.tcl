# A `continue` in the step of a `for`: in 8.4 no loop of the script takes it (#3461).
proc p {} {foreach o {1 2} {for {set i 0} {$i < 2} {incr i; continue} {lappend r $i}; lappend r end}; set r}
puts [catch p r]:$r
proc w {} {set o 0; while {$o < 3} {incr o; if {$o < 5} {for {set i 0} {$i < 2} {incr i; continue} {lappend r $o}}; lappend r end}; set r}
puts [catch w r]:$r
proc inner {} {for {set i 0} {$i < 2} {incr i; continue} {}}
proc c {} {foreach x {1 2} {catch inner m; lappend r $m; if {$x == 1} continue; lappend r y}; set r}
puts [catch c r]:$r
proc s {} {foreach x {1 2} {set s {incr i; continue}; for {set i 0} {$i < 2} $s {}; lappend r a}; lappend r b}
puts [catch s r]:$r
foreach o {1 2} {for {set i 0} {$i < 2} {incr i; continue} {puts $i}; puts end}
puts top
set o 0
while {$o < 2} {incr o; for {set i 0} {$i < 2} {incr i; continue} {puts $i}; puts end}
puts last
