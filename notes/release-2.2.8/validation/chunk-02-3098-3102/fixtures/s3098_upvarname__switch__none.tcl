proc Make {n} {upvar 1 $n a; set a 1}
switch x {x {Make absent} default {}}
puts $absent
