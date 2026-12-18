puts "FXMARK 29_2415__catch-ok-header"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n 1
if {[catch {bump n} msg]} {puts err} else {puts ok}
puts $n
