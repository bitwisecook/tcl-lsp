proc Make {n} {upvar 1 $n a; set a 1}
if {[llength $::argv] > 5} {set absent 0} else {Make absent}
puts $absent
