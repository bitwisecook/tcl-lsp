puts "FXMARK 30_2415__catch-statement"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n foo
set r [catch {bump n} msg]
puts $r
puts $n
