proc {a[b} {} {return bracket}
proc {a\b} {} {return backslash}
proc {foo$a} {x} {return "ran $x"}
proc fooX {x} {return wrong}
set a X
puts [{a[b}]
puts [{a\b}]
puts [{foo$a} 3]
{foo$a} 4
puts [catch {foo$a 5} m]:$m
