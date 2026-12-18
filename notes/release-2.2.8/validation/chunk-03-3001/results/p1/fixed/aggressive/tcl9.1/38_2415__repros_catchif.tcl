puts "FXMARK 38_2415__repros_catchif"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n 1
if {[catch {bump n} msg]} {puts err} else {puts ok}
puts $n
