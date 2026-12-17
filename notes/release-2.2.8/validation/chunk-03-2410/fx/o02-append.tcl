proc ap {n v} {upvar 1 $n s; append s $v}
proc c {} {ap ::g xyz}
set g abc
c
puts $g
