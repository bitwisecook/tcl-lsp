proc Make {n} {upvar 1 $n a; set a 1}
while {0} {Make absent}
puts $absent
