proc Make {args} {}
Make absent
proc Make {n} {upvar 1 $n a; set a 1}
Make absent
puts $absent
