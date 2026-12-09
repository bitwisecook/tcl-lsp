proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
set n 1
while {[bump n] < 3} {}
puts $n
