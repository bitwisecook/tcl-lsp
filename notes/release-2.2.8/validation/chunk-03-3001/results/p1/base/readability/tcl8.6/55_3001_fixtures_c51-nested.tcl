puts "FXMARK 55_3001_fixtures_c51-nested"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
proc p {} {set n foo; if {[catch {catch {bump n} m; error x} msg]} {puts err}; puts $n}
p
