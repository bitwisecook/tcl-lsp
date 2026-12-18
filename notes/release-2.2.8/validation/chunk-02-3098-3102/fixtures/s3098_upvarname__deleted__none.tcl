proc Make {n} {upvar 1 $n a; set a 1}
rename Make {}
catch {Make absent}
puts $absent
