puts "FXMARK 54_3001_fixtures_c51-catch"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n foo
if {[catch {bump n} msg]} {puts err}
puts $n
