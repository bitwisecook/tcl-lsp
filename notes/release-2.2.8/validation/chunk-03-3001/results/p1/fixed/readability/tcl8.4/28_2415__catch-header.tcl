puts "FXMARK 28_2415__catch-header"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n foo
if {[catch {bump n} msg]} {puts err}
puts $n
