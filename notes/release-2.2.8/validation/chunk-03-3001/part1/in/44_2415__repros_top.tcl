puts "FXMARK 44_2415__repros_top"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n 1
if {[bump n] == 2} {puts yes} else {puts no}
puts $n
