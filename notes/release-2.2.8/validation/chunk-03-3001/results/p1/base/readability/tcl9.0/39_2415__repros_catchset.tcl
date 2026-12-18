puts "FXMARK 39_2415__repros_catchset"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n 1
set r [catch {bump n} msg]
puts "$r $n"
