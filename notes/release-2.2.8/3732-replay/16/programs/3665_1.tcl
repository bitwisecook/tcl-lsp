proc {foo$a} {x} {return "ran $x"}
puts [catch {{foo$a} 1} m]:$m
puts [{foo$a} 2]
