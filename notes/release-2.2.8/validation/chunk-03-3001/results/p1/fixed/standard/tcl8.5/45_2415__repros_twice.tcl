puts "FXMARK 45_2415__repros_twice"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
proc twice {name} {upvar 1 $name w; bump w; bump w}
set n 1
if {[twice n] == 3} {puts yes}
puts $n
