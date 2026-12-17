proc bump {n} {upvar 1 $n v; incr v}
oo::class create K {method m {} {bump ::g}}
set g 1
[K new] m
puts $g
