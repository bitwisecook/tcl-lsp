catch {Make absent}
proc Make {n} {upvar 1 $n a; set a 1}
puts $absent
