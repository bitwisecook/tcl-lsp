proc app {n v} {upvar 1 $n l; lappend l $v}
proc c {} {app ::g a}
set g {}
c
puts $g
