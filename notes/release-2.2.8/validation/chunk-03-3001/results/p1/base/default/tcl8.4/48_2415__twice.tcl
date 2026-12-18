puts "FXMARK 48_2415__twice"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
proc twice {name} {upvar 1 $name w; bump w; bump w}
set n 1
if {[twice n] == 3} {puts yes} else {puts no}
puts $n
