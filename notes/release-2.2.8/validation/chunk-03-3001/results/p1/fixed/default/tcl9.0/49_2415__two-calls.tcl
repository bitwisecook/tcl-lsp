puts "FXMARK 49_2415__two-calls"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set a 1
set b 5
if {[bump a] == 2 && [bump b] == 6} {puts yes} else {puts no}
puts "$a $b"
