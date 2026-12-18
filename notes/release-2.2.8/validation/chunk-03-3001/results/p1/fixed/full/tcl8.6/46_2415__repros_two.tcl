puts "FXMARK 46_2415__repros_two"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set a 1
set b 5
if {[bump a] == 2 && [bump b] == 6} {puts yes}
puts "$a $b"
