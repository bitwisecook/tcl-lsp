puts "FXMARK 37_2415__no-else"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n 1
if {[bump n] == 2} {puts yes}
puts $n
